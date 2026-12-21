//! Grimacs's commands (Rust only, Grimacs, issue #492): what each key and M-x name does (docs/GRIMACS.md, section
//! 2), the files behind the buffers (opening, saving, a file changed on disk, auto-save files), the minibuffer's
//! questions and their answers, and grimacs.ini (the recent files, bookmarks, buffers and the last transcriber).
//!
//! Every path goes through roam.rs's resolver (roam_rel_ok, roam_resolve_rel, roam_abs_of, roam_autosave_of):
//! nothing here builds a path to a note by hand, and nothing outside the notes folder is opened or written but
//! grimacs.ini itself.

use crate::grimacs::{self as g, cur, echo, st, Ask, Buffer, Capture, Kind, Loc, Stamp, Then, GRIMACS_BUFFERS_MAX, SAVE_IDLE_MS, SAVE_RETRY_MS};
use crate::{gfile, light};
use crate::grimacskeys::{cmd_by_name, Cmd, COMMANDS};
use crate::grimacsmini::*;
use crate::notelink::{link_at, link_text, LinkTo, NoteLink};
use crate::prelude::*;
use crate::roam::*;
use crate::roam::Template;
use crate::textedit::{word_left, word_right, TEXT_MAX};
use crate::textview::*;

/// grimacs.ini's largest (read and written).
pub(crate) const INI_MAX: usize = 64 * 1024;
/// The recent files and notebooks kept at most (recentf-max-saved-items's largest; the init file's value, 20 by
/// default, is the list's length).
pub(crate) const RECENT_MAX: usize = 100;
/// The mark ring's places kept.
const MARKS_MAX: usize = 16;

// ---- grimacs.ini ----

/// grimacs.ini as read: its lines by key, unknown keys carried as they were.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ini {
    /// a path relative to notes, or `n:<notebook id>:p<page id>`; on a computer also a file's path as shown (`~/...`,
    /// `file-recent=`); the newest first, RECENT_MAX of both kinds together
    pub recent: Vec<String>,
    /// (offset, path, name): a note's path relative to notes; on a computer also a file's as shown
    /// (`file-bookmark=`)
    pub bookmarks: Vec<(usize, String, String)>,
    /// (caret, path): the buffers of the last visit
    pub buffers: Vec<(usize, String)>,
    /// (caret, path as shown): the computer files' buffers of the last visit (`file-buffer=`)
    pub file_buffers: Vec<(usize, String)>,
    pub transcriber: String,
    /// evil mode on (`evil=1`)
    pub evil: bool,
    /// org-pretty off (`pretty=0`; on is the default)
    pub plain: bool,
    /// the text's size in percent of the body's (`zoom=`, TEXT_SCALE_MIN to TEXT_SCALE_MAX); 0 for the default
    pub zoom: u16,
    pub unknown: Vec<String>,
    /// the text last read or written, and whether the file may be written (not when it could not be read whole)
    pub written: String,
    pub locked: bool,
}

/// The first line of grimacs.ini.
const INI_HEAD: &str = "# Grimoire: Grimacs's recent files, bookmarks and buffers (deleting it forgets them)\n";

/// A recent entry Grimacs may keep: a note's path relative to notes, or a notebook's page as `n:<nb>:p<pid>`.
fn recent_ok(v: &str) -> bool {
    if v.starts_with("n:") {
        nav_external_target(v).is_some_and(|(nb, pid)| v == format!("n:{nb}:p{pid}"))
    } else {
        roam_rel_ok(v, true)
    }
}

/// A name or a value kept on one line of the file.
fn line_ok(v: &str) -> bool {
    !v.chars().any(|c| c.is_control() && c != '\t')
}

/// A computer file's path as grimacs.ini keeps it (`~/...` or absolute): one `expand` takes (a path that no longer
/// opens is kept, and refused only when opened).
fn file_entry_ok(v: &str, r: &dyn gfile::FileReach) -> bool {
    !v.is_empty() && line_ok(v) && !v.contains('\t') && (v.starts_with('~') || r.split_root(v).is_some()) && gfile::expand(v, r.home(), r).is_ok()
}

/// grimacs.ini's text read strictly: a known key's line whose path fails roam_rel_ok (or whose `n:` form fails
/// nav_external_target) or whose number is not one is dropped; an unknown key's line is carried as it is; a line
/// that is no `key=value` is dropped.
pub(crate) fn ini_parse(text: &str) -> Ini {
    let mut ini = Ini::default();
    // (the `file-` keys are a computer's: elsewhere carried as they are)
    let reach = light::files_reach();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "recent" => {
                if recent_ok(v) && !ini.recent.iter().any(|r| r == v) && ini.recent.len() < RECENT_MAX {
                    ini.recent.push(v.to_string());
                }
            }
            "bookmark" => {
                let Some((off, rest)) = v.split_once(',') else { continue };
                let (rel, name) = rest.split_once('\t').unwrap_or((rest, ""));
                if let (Ok(off), true) = (off.parse::<usize>(), roam_rel_ok(rel, true) && line_ok(name)) {
                    let name = if name.is_empty() { rel } else { name };
                    ini.bookmarks.push((off, rel.to_string(), name.to_string()));
                }
            }
            "buffer" => {
                let Some((caret, rel)) = v.split_once(',') else { continue };
                if let (Ok(c), true) = (caret.parse::<usize>(), roam_rel_ok(rel, true)) {
                    if !ini.buffers.iter().any(|b| b.1 == rel) && ini.buffers.len() < GRIMACS_BUFFERS_MAX {
                        ini.buffers.push((c, rel.to_string()));
                    }
                }
            }
            "file-recent" if reach.is_some() => {
                if reach.is_some_and(|r| file_entry_ok(v, r)) && !ini.recent.iter().any(|r| r == v) && ini.recent.len() < RECENT_MAX {
                    ini.recent.push(v.to_string());
                }
            }
            "file-bookmark" if reach.is_some() => {
                let Some((off, rest)) = v.split_once(',') else { continue };
                let (path, name) = rest.split_once('\t').unwrap_or((rest, ""));
                if let (Ok(off), true) = (off.parse::<usize>(), reach.is_some_and(|r| file_entry_ok(path, r)) && line_ok(name)) {
                    let name = if name.is_empty() { path } else { name };
                    ini.bookmarks.push((off, path.to_string(), name.to_string()));
                }
            }
            "file-buffer" if reach.is_some() => {
                let Some((caret, path)) = v.split_once(',') else { continue };
                if let (Ok(c), true) = (caret.parse::<usize>(), reach.is_some_and(|r| file_entry_ok(path, r))) {
                    if !ini.file_buffers.iter().any(|b| b.1 == path) && ini.file_buffers.len() < GRIMACS_BUFFERS_MAX {
                        ini.file_buffers.push((c, path.to_string()));
                    }
                }
            }
            "transcriber" => ini.transcriber = v.to_string(),
            "evil" if v == "1" || v == "0" => ini.evil = v == "1",
            "evil" => {}
            "pretty" if v == "1" || v == "0" => ini.plain = v == "0",
            "pretty" => {}
            "zoom" => {
                if let Ok(z) = v.parse::<u16>() {
                    ini.zoom = if (TEXT_SCALE_MIN..=TEXT_SCALE_MAX).contains(&z) && z != TEXT_SCALE_DEFAULT { z } else { 0 };
                }
            }
            _ => ini.unknown.push(line.to_string()),
        }
    }
    ini
}

/// grimacs.ini's text as written, at most INI_MAX bytes (the oldest bookmarks left out past it).
pub(crate) fn ini_text(ini: &Ini) -> String {
    let mut rest = String::new();
    for (c, rel) in &ini.buffers {
        rest.push_str(&format!("buffer={c},{rel}\n"));
    }
    for (c, path) in &ini.file_buffers {
        rest.push_str(&format!("file-buffer={c},{path}\n"));
    }
    if !ini.transcriber.is_empty() {
        rest.push_str(&format!("transcriber={}\n", ini.transcriber));
    }
    if ini.evil {
        rest.push_str("evil=1\n");
    }
    if ini.plain {
        rest.push_str("pretty=0\n");
    }
    if ini.zoom != 0 {
        rest.push_str(&format!("zoom={}\n", ini.zoom));
    }
    for u in &ini.unknown {
        rest.push_str(u);
        rest.push('\n');
    }
    let mut out = String::from(INI_HEAD);
    // (a note or a page as `recent=`, a computer file as `file-recent=`, in one order)
    for r in &ini.recent {
        let key = if recent_ok(r) { "recent" } else { "file-recent" };
        let line = format!("{key}={r}\n");
        // (the oldest left out past half the file's size: a hundred long paths would pass it)
        if out.len() + line.len() > INI_MAX / 2 {
            break;
        }
        out.push_str(&line);
    }
    let marks: Vec<String> = ini
        .bookmarks
        .iter()
        .map(|(o, rel, name)| format!("{}={o},{rel}\t{name}\n", if roam_rel_ok(rel, true) { "bookmark" } else { "file-bookmark" }))
        .collect();
    let mut len = out.len() + rest.len() + marks.iter().map(|m| m.len()).sum::<usize>();
    let mut skip = 0;
    while len > INI_MAX && skip < marks.len() {
        len -= marks[skip].len();
        skip += 1;
    }
    for m in &marks[skip..] {
        out.push_str(m);
    }
    out.push_str(&rest);
    out
}

fn ini_path() -> String {
    format!("{}/grimacs.ini", store_root())
}

/// grimacs.ini read (once a run), and the last visit's buffers put back, each read when first shown.
pub(crate) fn ini_load(a: &mut App) {
    let path = ini_path();
    let (ini, locked) = match read_file_max(&path, INI_MAX) {
        Some(b) => (ini_parse(&String::from_utf8_lossy(&b)), false),
        // (none: a fresh one; there but unreadable or too big: never written over)
        None => (Ini::default(), std::fs::symlink_metadata(&path).is_ok()),
    };
    let s = st(a);
    s.ini_read = true;
    s.ini = ini;
    s.ini.locked = locked;
    s.ini.written = if locked { String::new() } else { ini_text(&s.ini) };
    s.evil.on = s.ini.evil;
    s.plain = s.ini.plain;
    let bufs = s.ini.buffers.clone();
    let files = s.ini.file_buffers.clone();
    for (caret, rel) in bufs {
        if buffer_of_rel(a, &rel).is_none() && file_buffers(a) < GRIMACS_BUFFERS_MAX {
            let name = unique_name(a, base_name(&rel));
            let folder = rel.rsplit_once('/').map_or("", |(d, _)| d).to_string();
            st(a).bufs.push(Buffer { name, loc: Loc::Note(rel), folder, lazy: true, caret0: caret, ..Default::default() });
        }
    }
    // (a computer's files: located again when first shown)
    let Some(r) = light::files_reach() else { return };
    for (caret, shown) in files {
        let Ok(lexical) = gfile::expand(&shown, r.home(), r) else { continue };
        let real = gfile::real_of(&lexical, r).map_or(lexical, |(p, _)| p);
        if buffer_of_real(a, &real, r).is_none() && file_buffers(a) < GRIMACS_BUFFERS_MAX {
            let name = file_buffer_name(a, &shown);
            let (mode, _) = gfile::mode_of(base_name(&shown));
            st(a).bufs.push(Buffer { name, loc: Loc::File { shown, real }, mode, lazy: true, caret0: caret, ..Default::default() });
        }
    }
}

/// grimacs.ini written when it changed: the buffers of files open now with their carets.
pub(crate) fn ini_save(a: &mut App) {
    let s = st(a);
    if !s.ini_read || s.ini.locked {
        return;
    }
    let caret = |b: &Buffer| if b.lazy { b.caret0 } else { b.doc.buf.caret() };
    s.ini.buffers = s.bufs.iter().filter(|b| b.kind == Kind::File && b.capture.is_none()).filter_map(|b| Some((caret(b), b.loc.rel()?.to_string()))).collect();
    // (a computer's files: only where they can be opened again)
    s.ini.file_buffers = match light::files_reach() {
        Some(_) => s.bufs.iter().filter(|b| b.kind == Kind::File).filter_map(|b| match &b.loc {
            Loc::File { shown, .. } => Some((caret(b), shown.clone())),
            _ => None,
        }).collect(),
        None => Vec::new(),
    };
    let text = ini_text(&s.ini);
    if text == s.ini.written {
        return;
    }
    if write_file_atomic(&ini_path(), text.as_bytes()) == 0 {
        st(a).ini.written = text;
    }
}

/// A file or a notebook's page put first in the recent list.
fn recent_push(a: &mut App, v: &str) {
    if !recent_ok(v) {
        return;
    }
    let max = st(a).config.vars.recentf_max.min(RECENT_MAX);
    let r = &mut st(a).ini.recent;
    r.retain(|x| x != v);
    r.insert(0, v.to_string());
    r.truncate(max);
}

// ---- buffers ----

/// A path's last part.
pub(crate) fn base_name(rel: &str) -> &str {
    rel.rsplit_once('/').map_or(rel, |(_, n)| n)
}

/// A buffer name not taken: `name`, else `name<2>`, `name<3>`...
pub(crate) fn unique_name(a: &mut App, name: &str) -> String {
    let taken = |s: &str, a: &mut App| st(a).bufs.iter().any(|b| b.name == s);
    if !taken(name, a) {
        return name.to_string();
    }
    (2..).map(|k| format!("{name}<{k}>")).find(|n| !taken(n, a)).unwrap_or_default()
}

pub(crate) fn buffer_of_rel(a: &mut App, rel: &str) -> Option<usize> {
    st(a).bufs.iter().position(|b| b.kind == Kind::File && b.rel() == rel)
}

fn file_buffers(a: &mut App) -> usize {
    st(a).bufs.iter().filter(|b| b.kind == Kind::File).count()
}

/// The buffer to kill to make room for another file: the file buffer shown least recently that is saved (not the
/// one in front, not a capture's, not one in conflict). None when every one has edits.
pub(crate) fn evict_pick(bufs: &[Buffer], cur: usize) -> Option<usize> {
    bufs.iter()
        .enumerate()
        .filter(|(i, b)| *i != cur && b.kind == Kind::File && !b.dirty && !b.conflict && b.capture.is_none())
        .min_by_key(|(_, b)| b.shown)
        .map(|(i, _)| i)
}

/// A file's stamp now: its size, modification time (ns) and inode; all zero when it is not there.
pub(crate) fn stamp_of(abs: &str) -> Stamp {
    use std::os::unix::fs::MetadataExt;
    match std::fs::symlink_metadata(abs) {
        Ok(m) => (m.size(), m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128, m.ino()),
        Err(_) => (0, 0, 0),
    }
}

/// What a file changed on disk means for its buffer (docs/GRIMACS.md, section 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiskSays {
    /// as it was read or last written
    Same,
    /// a buffer with no edits: read again
    Revert,
    /// a buffer with edits, and the question may be asked now
    Ask,
    /// a buffer with edits, and nothing may be asked now: kept, in conflict; the file is never written over
    Keep,
}

pub(crate) fn disk_says(was: Stamp, now: Stamp, dirty: bool, can_ask: bool) -> DiskSays {
    if was == now {
        DiskSays::Same
    } else if !dirty {
        DiskSays::Revert
    } else if can_ask {
        DiskSays::Ask
    } else {
        DiskSays::Keep
    }
}

/// Whether Grimacs is in front with nothing asked: a question may be put.
fn may_ask(a: &mut App) -> bool {
    a.scr == ScreenId::Grimacs && st(a).open && !st(a).mini.open
}

/// Buffer `i`'s file looked at (DESIGN's changed-on-disk rule): true when it is as it was. A clean buffer is read
/// again ("Reverted buffer from file"); one with edits is asked about when `can_ask` and nothing else is asked,
/// else flagged in conflict.
pub(crate) fn check_disk(a: &mut App, i: usize, can_ask: bool) -> bool {
    let Some(b) = st(a).bufs.get(i) else { return true };
    if b.kind != Kind::File || b.lazy {
        return true;
    }
    let now = match &b.loc {
        Loc::File { real, .. } => gfile::stamp(real),
        _ => {
            let Some(abs) = roam_abs_of(b.rel()) else { return true };
            stamp_of(&abs)
        }
    };
    let (was, dirty) = (b.stamp, b.dirty);
    let ask = can_ask && may_ask(a);
    match disk_says(was, now, dirty, ask) {
        DiskSays::Same => true,
        DiskSays::Revert => {
            if now == (0, 0, 0) {
                // (the file gone: the buffer kept as it is, a save makes it again)
                st(a).bufs[i].stamp = now;
                return true;
            }
            if revert(a, i) {
                // TRANSLATORS: Grimacs's echo area when a note with no edits was changed by another program and is
                // read again. One line of about 1000 px at 44 px.
                echo(a, tr("Reverted buffer from file"));
            }
            false
        }
        DiskSays::Ask => {
            st(a).bufs[i].conflict = true;
            ask_conflict(a, i, Then::Nothing);
            false
        }
        DiskSays::Keep => {
            st(a).bufs[i].conflict = true;
            false
        }
    }
}

/// Why Notes reach refuses a typed path (docs/GRIMACS.md 2.6), by the first rule it breaks: out of Notes (a
/// leading `/` or `~`, a `\`, `:` or control character, or a `..` above Notes); more than 8 parts; a name starting
/// with `.` or `#`; not a `.org` or `.md` note. roam.rs's pinned rules decide what opens; this says why something
/// does not.
pub(crate) fn note_refusal(typed: &str) -> &'static str {
    let mut parts: Vec<&str> = Vec::new();
    let mut out = typed.starts_with(['/', '~']) || typed.chars().any(|c| c == '\\' || c == ':' || c.is_control());
    for p in typed.split('/') {
        match p {
            "" | "." => {}
            ".." => out |= parts.pop().is_none(),
            p => parts.push(p),
        }
    }
    let name = parts.last().copied().unwrap_or("");
    if out || name.is_empty() {
        return tr("Grimacs visits files in Notes only.");
    }
    if parts.len() > 8 {
        // TRANSLATORS: Grimacs's echo area for a path in Notes with more than 8 parts (folders and the note's
        // name, Notes itself counted as the first folder). One line of about 1000 px at 44 px.
        return tr("Notes go at most 8 folders deep.");
    }
    if parts.iter().any(|p| p.starts_with(['.', '#'])) {
        // TRANSLATORS: Grimacs's echo area for a path in Notes with a folder or name starting with "." or "#"
        // (hidden names, and Emacs's auto-save files #name#). Keep ". or #". One line of about 1100 px at 44 px.
        return tr("A name in Notes can't start with . or #.");
    }
    if !roam_rel_ok(name, true) && roam_rel_ok(name, false) {
        // TRANSLATORS: Grimacs's echo area for a file in Notes that is not a note (a name not ending in .org or
        // .md). Keep ".org" and ".md". One line of about 1000 px at 44 px.
        return tr("Notes holds .org and .md notes only.");
    }
    tr("Grimacs visits files in Notes only.")
}

/// The echo for a Notes folder that is not one Grimacs can use (a file or a link in its place, or none made).
pub(crate) fn notes_unusable(a: &mut App) {
    let dir = match light::files_reach() {
        Some(r) => gfile::abbreviate(&roam_dir(), r),
        None => roam_dir(),
    };
    // TRANSLATORS: Grimacs's echo area when its notes folder is missing and cannot be made, or is a file or a link:
    // %s is the folder's path. One line of about 1700 px at 44 px.
    echo(a, &cformat!(tr("Notes (%s) is not a folder Grimacs can use."), dir.as_str()));
}

/// A note's folder as the make-folders question shows it: `~/` standing for Notes, as C-x C-f's prompt has it on
/// Notes reach; on a computer, its path with home as `~`.
fn note_dir_shown(rel: &str) -> String {
    let folder = rel.rsplit_once('/').map_or("", |(d, _)| d);
    match light::files_reach() {
        Some(r) => format!("{}/", gfile::abbreviate(&format!("{}/{folder}", roam_dir()), r).trim_end_matches('/')),
        None => format!("~/{folder}/"),
    }
}

/// A file's bytes as a doc, or the echo saying why it does not open. A new note whose folders are not there yet is
/// an empty doc, with true as its fourth part.
fn read_doc(a: &mut App, rel: &str) -> Option<(TextDoc, ReadOnlyWhy, Stamp, bool)> {
    let Some((abs, missing)) = roam_abs_of(rel).map(|p| (p, 0)).or_else(|| roam_abs_planned(rel)) else {
        if roam_dir_ensure().is_err() {
            notes_unusable(a);
        } else {
            echo(a, tr("Grimacs visits files in Notes only."));
        }
        return None;
    };
    let stamp = if missing > 0 { (0, 0, 0) } else { stamp_of(&abs) };
    // (a name too long for a save's `.tmp` and the auto-save file: never made here, and opened read only)
    let saves = roam_name_saves(rel);
    if stamp == (0, 0, 0) {
        if !saves {
            echo(a, tr("Couldn't make note."));
            return None;
        }
        // (a new file: an empty buffer, written at its first save)
        let (d, _) = textdoc_open(b"", dialect_of(rel), true)?;
        return Some((d, ReadOnlyWhy::No, stamp, missing > 0));
    }
    if stamp.0 > TEXT_MAX as u64 {
        // TRANSLATORS: (also) a text note's toast for a file over its size limit.
        echo(a, tr("File too large to open."));
        return None;
    }
    let Some(bytes) = read_file_max(&abs, TEXT_MAX) else {
        echo(a, tr("Couldn't open file."));
        return None;
    };
    let Some((d, why)) = textdoc_open(&bytes, dialect_of(rel), saves) else {
        echo(a, tr("File too large to open."));
        return None;
    };
    Some((d, why, stamp, false))
}

/// A new `.org` or `.md` note opened by name (C-x C-f, a link to a file in Notes) starts with the header a node made by
/// C-c n f has: its id drawer (or front matter) and its title, the file's name without its extension, the caret
/// where typing starts. The buffer is modified, so the note is written as one typed in (#550).
fn new_note_header(a: &mut App, i: usize, rel: &str) {
    let name = base_name(rel);
    let (title, md) = match name.rsplit_once('.') {
        Some((t, "org")) => (t, false),
        Some((t, "md")) => (t, true),
        _ => return,
    };
    if title.is_empty() || !st(a).bufs[i].doc.buf.text().is_empty() {
        return;
    }
    let Some((text, caret)) = crate::roam::roam_new_file_text(title, md) else { return };
    let b = &mut st(a).bufs[i];
    if textdoc_replace(&mut b.doc, 0, 0, &text, now_ms()) {
        b.doc.buf.set_caret(caret.min(text.len()), false);
        b.dirty = true;
        b.edited_at = now_ms() | 1;
    }
}

/// What a file buffer says as it opens: read only, or an auto-save file newer than the file.
fn open_notices(a: &mut App, i: usize) {
    if matches!(st(a).bufs[i].loc, Loc::File { .. }) {
        file_notices(a, i);
        return;
    }
    let (name, rel, ro, stamp, missing) = {
        let b = &st(a).bufs[i];
        (b.name.clone(), b.rel().to_string(), b.doc.readonly, b.stamp, b.dirs_missing)
    };
    if stamp == (0, 0, 0) && !ro {
        new_note_header(a, i, &rel);
        // TRANSLATORS: Grimacs's echo area (Emacs's words) when C-x C-f names a file that is not there yet: an empty
        // buffer, the file written at its first save. Keep the parentheses. One line of about 500 px at 44 px.
        echo(a, tr("(New file)"));
        if missing {
            // TRANSLATORS: Grimacs's echo area (Emacs's words) when the new file's folders are not there either; M-x
            // make-directory and RET are a command and a key (keep them). One line of about 1900 px at 44 px.
            echo(a, tr("Use M-x make-directory RET RET to create the directory and its parents"));
        }
        return;
    }
    if ro && !roam_name_saves(&rel) {
        // TRANSLATORS: Grimacs's echo area for a note whose file name is too long for a save to write (made by
        // another program): %s is the file's name. About 1500 px at 44 px.
        echo(a, &cformat!(tr("%s opened read only: its name is too long to save."), name.as_str()));
        return;
    }
    if ro {
        // TRANSLATORS: Grimacs's echo area (and a text note's toast) for a file a save could not write back as it
        // is (not UTF-8, a control character, mixed line endings): %s is the file's name. About 1500 px at 44 px.
        echo(a, &cformat!(tr("%s opened read only: saving would change it."), name.as_str()));
        return;
    }
    if let Some(auto) = roam_autosave_of(&rel) {
        let t = stamp_of(&auto);
        if t != (0, 0, 0) && t.1 > stamp.1 {
            // TRANSLATORS: Grimacs's echo area (Emacs's words) when a note's auto-save file (#name#, its unsaved
            // edits) is newer than the note: %s is the note's name; M-x recover-this-file is a command (keep it).
            // One line of about 1700 px at 44 px.
            echo(a, &cformat!(tr("%s has auto save data; consider M-x recover-this-file"), name.as_str()));
        }
    }
}

/// A buffer grimacs.ini put back read now (its first show). False when it no longer opens (it is dropped).
/// Buffer `i` read when grimacs.ini put it back unread (its text needed now). False when it cannot be.
pub(crate) fn loaded(a: &mut App, i: usize) -> bool {
    !st(a).bufs[i].lazy || load_lazy(a, i)
}

fn load_lazy(a: &mut App, i: usize) -> bool {
    let rel = st(a).bufs[i].rel().to_string();
    let got = match st(a).bufs[i].loc.clone() {
        Loc::File { shown, .. } => lazy_file(a, i, &shown),
        _ => read_doc(a, &rel),
    };
    let Some((mut d, why, stamp, missing)) = got else {
        st(a).bufs.remove(i);
        return false;
    };
    let c = st(a).bufs[i].caret0.min(d.buf.len());
    d.buf.set_caret(c, false);
    let b = &mut st(a).bufs[i];
    b.doc = d;
    b.why = why;
    b.stamp = stamp;
    b.dirs_missing = missing;
    b.lazy = false;
    open_notices(a, i);
    true
}

/// A computer file grimacs.ini put back, located again and read (a path that no longer opens: None, the echo saying
/// why).
fn lazy_file(a: &mut App, i: usize, shown: &str) -> Option<(TextDoc, ReadOnlyWhy, Stamp, bool)> {
    let r = light::files_reach()?;
    let (real, missing, forced) = match gfile::locate(shown, r.home(), r) {
        Ok(gfile::Located::File { real, missing, .. }) => (real, missing, None),
        Ok(gfile::Located::ReadOnly { real, notes, .. }) => (real, 0, Some(if notes { ReadOnlyWhy::NotANote } else { ReadOnlyWhy::Grimoire })),
        _ => {
            echo(a, tr("Couldn't open file."));
            return None;
        }
    };
    let (d, why, stamp) = file_doc(a, shown, &real, missing, forced, r)?;
    st(a).bufs[i].loc = Loc::File { shown: shown.to_string(), real };
    Some((d, why, stamp, missing > 0))
}

/// Where a visit puts the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Keep,
    At(usize),
    /// a `file:` link's `::search`: a line number, `*Heading`, or text
    Search(String),
}

/// A link's `::search` in a text: `12` line 12's start, `*Heading` that heading's line, other text found.
pub(crate) fn search_offset(text: &str, s: &str) -> Option<usize> {
    if let Ok(n) = s.trim().parse::<usize>() {
        let n = n.max(1);
        let mut at = 0;
        for _ in 1..n {
            at = text[at..].find('\n').map(|k| at + k + 1)?;
        }
        return Some(at);
    }
    if let Some(h) = s.strip_prefix('*') {
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            let l = line.trim_end_matches(['\n', '\r']);
            let rest = l.trim_start_matches('*');
            if l.starts_with('*') && rest.starts_with(' ') && rest.trim() == h.trim() {
                return Some(at);
            }
            at += line.len();
        }
        return None;
    }
    let lower = text.to_lowercase();
    (lower.len() == text.len()).then(|| lower.find(&s.to_lowercase())).flatten()
}

/// Visits the note at `rel` (relative to notes): its buffer if it has one, else a new one read through roam_abs_of
/// and textdoc_open (a 9th file kills the least recently shown saved one). False, with the echo saying why, when it
/// does not open.
pub(crate) fn visit(a: &mut App, rel: &str, place: Place) -> bool {
    if !roam_rel_ok(rel, true) {
        echo(a, note_refusal(rel));
        return false;
    }
    let fresh = buffer_of_rel(a, rel).is_none();
    let i = match buffer_of_rel(a, rel) {
        Some(i) => i,
        None => {
            let Some((d, why, stamp, dirs_missing)) = read_doc(a, rel) else { return false };
            if !make_room(a) {
                return false;
            }
            let name = unique_name(a, base_name(rel));
            let folder = rel.rsplit_once('/').map_or("", |(d, _)| d).to_string();
            st(a).bufs.push(Buffer { name, loc: Loc::Note(rel.to_string()), folder, doc: d, why, stamp, dirs_missing, ..Default::default() });
            let i = st(a).bufs.len() - 1;
            open_notices(a, i);
            i
        }
    };
    recent_push(a, rel);
    made_and_shown(a, i, fresh, place)
}

/// A note's buffer, made (not shown) when none visits it yet, as org-roam's find-file-noselect makes it
/// (grimacsroamedit.rs): its index. None when the note cannot be read or no buffer may be made (said in the echo
/// area).
pub(crate) fn note_buffer(a: &mut App, rel: &str) -> Option<usize> {
    if !roam_rel_ok(rel, true) {
        echo(a, note_refusal(rel));
        return None;
    }
    if let Some(i) = buffer_of_rel(a, rel) {
        return (!st(a).bufs[i].lazy || load_lazy(a, i)).then_some(i);
    }
    let (d, why, stamp, dirs_missing) = read_doc(a, rel)?;
    if !make_room(a) {
        return None;
    }
    let name = unique_name(a, base_name(rel));
    let folder = rel.rsplit_once('/').map_or("", |(d, _)| d).to_string();
    st(a).bufs.push(Buffer { name, loc: Loc::Note(rel.to_string()), folder, doc: d, why, stamp, dirs_missing, ..Default::default() });
    Some(st(a).bufs.len() - 1)
}

/// A visited buffer shown; one just made runs its mode's hooks and find-file-hook (grimacsrun.rs) once it is in
/// front.
fn made_and_shown(a: &mut App, i: usize, fresh: bool, place: Place) -> bool {
    let name = st(a).bufs[i].name.clone();
    if !place_and_show(a, i, place) {
        return false;
    }
    if fresh {
        if let Some(i) = g::buf_index(a, &name) {
            crate::grimacsrun::visited(a, i);
        }
    }
    true
}

/// Buffer `i` (just visited) read when grimacs.ini put it back, its caret put as `place` says, and shown.
fn place_and_show(a: &mut App, i: usize, place: Place) -> bool {
    if st(a).bufs[i].lazy && !load_lazy(a, i) {
        return false;
    }
    let b = &mut st(a).bufs[i];
    let at = match place {
        Place::Keep => None,
        Place::At(o) => Some(o),
        Place::Search(s) => search_offset(b.doc.buf.text(), &s),
    };
    if let Some(o) = at {
        let o = o.min(b.doc.buf.len());
        b.doc.buf.set_caret(o, false);
        b.doc.hist.seal();
    }
    show(a, i);
    true
}

/// Room for one more file buffer: the least recently shown saved one killed ("Killed buffer %s to make room"); with
/// every one edited, the least recently shown is written first. False when none can go.
fn make_room(a: &mut App) -> bool {
    if file_buffers(a) < GRIMACS_BUFFERS_MAX {
        return true;
    }
    let cur = st(a).cur;
    // (a note with edits is written first; a computer file's are never written but by a save asked for)
    let note = st(a).bufs.iter().enumerate().filter(|(i, b)| *i != cur && b.kind == Kind::File && b.capture.is_none() && b.loc.rel().is_some()).min_by_key(|(_, b)| b.shown).map(|(i, _)| i);
    if evict_pick(&st(a).bufs, cur).is_none() && note.is_none() {
        // TRANSLATORS: Grimacs's echo area when a ninth file is opened and every open file has unsaved edits that are
        // written only when asked (files on a computer): C-x s saves them. One line of about 1500 px at 44 px.
        echo(a, tr("No room: save or kill a buffer first (C-x s)."));
        return false;
    }
    let pick = evict_pick(&st(a).bufs, cur).or_else(|| {
        let i = note?;
        (save_quiet(a, i) && !st(a).bufs[i].dirty).then_some(i)
    });
    let Some(i) = pick else {
        // TRANSLATORS: Grimacs's echo area when a note could not be written (the storage full, or the file
        // refused). One line of about 600 px at 44 px.
        echo(a, tr("Not saved"));
        return false;
    };
    let name = st(a).bufs[i].name.clone();
    kill_at(a, i);
    // TRANSLATORS: Grimacs's echo area when a ninth note is opened and the note shown least recently (saved) is
    // closed to keep eight: %s is its name. One line of about 1500 px at 44 px.
    echo(a, &cformat!(tr("Killed buffer %s to make room"), name.as_str()));
    true
}

/// Buffer `i` taken out (nothing saved here), the one in front kept in front.
pub(crate) fn kill_at(a: &mut App, i: usize) {
    let s = st(a);
    if i < 3 || i >= s.bufs.len() {
        return;
    }
    s.bufs.remove(i);
    if s.cur > i {
        s.cur -= 1;
    } else if s.cur == i {
        s.cur = recent_other(s, usize::MAX);
    }
}

/// The buffer shown most recently but `but` (the dashboard when there is none).
fn recent_other(s: &g::GrimacsState, but: usize) -> usize {
    // (ties: the first, so *scratch* before *Messages* when neither was shown)
    s.bufs.iter().enumerate().filter(|(i, _)| *i != but).max_by_key(|(i, b)| (b.shown, std::cmp::Reverse(*i))).map_or(0, |(i, _)| i)
}

/// Buffer `i` in front: read now when grimacs.ini put it back, its file looked at, the screen drawn again.
pub(crate) fn show(a: &mut App, i: usize) {
    let mut i = i;
    if st(a).bufs.get(i).is_some_and(|b| b.lazy) && !load_lazy(a, i) {
        i = 0;
    }
    let s = st(a);
    if i >= s.bufs.len() {
        return;
    }
    if s.cur != i {
        s.mark = false;
    }
    s.cur = i;
    s.shown += 1;
    let n = s.shown;
    s.bufs[i].shown = n;
    s.bufs[i].asked = false;
    s.evil.shown();
    let r0 = s.redraws;
    check_disk(a, i, true);
    if st(a).redraws == r0 {
        g::redraw(a);
    }
}

/// A buffer of generated text (*org-roam*, *Bookmark List*, *Messages*) made or filled again
/// and shown; `q` goes back to the buffer it was opened from.
pub(crate) fn special(a: &mut App, kind: Kind, name: &str, text: &str, d: Dialect) {
    let back = cur(a).name.clone();
    let doc = TextDoc::new(text, d, true);
    let i = match g::buf_index(a, name) {
        Some(i) => {
            let b = &mut st(a).bufs[i];
            b.doc = doc;
            b.kind = kind;
            if b.name != back {
                b.back = back;
            }
            i
        }
        None => {
            st(a).bufs.push(Buffer { name: name.to_string(), kind, doc, back, ..Default::default() });
            st(a).bufs.len() - 1
        }
    };
    show(a, i);
}

/// `q`: a generated buffer goes back to the buffer it came from; the dashboard to the last buffer shown (none:
/// it stays).
pub(crate) fn quit_window(a: &mut App) {
    let back = cur(a).back.clone();
    let to = g::buf_index(a, &back).filter(|&i| i != st(a).cur);
    let s = st(a);
    let to = to.or_else(|| {
        let i = recent_other(s, s.cur);
        (i != s.cur && s.bufs[i].shown > 0).then_some(i)
    });
    if let Some(i) = to {
        show(a, i);
    }
}

// ---- reading and writing ----

/// Buffer `i` read again from its file (one undo step when it stays writable, so an undo gives the edits back).
/// False when the file does not read.
pub(crate) fn revert(a: &mut App, i: usize) -> bool {
    let rel = st(a).bufs[i].rel().to_string();
    let got = match st(a).bufs[i].loc.clone() {
        Loc::File { shown, real } => {
            let forced = Some(st(a).bufs[i].why).filter(|w| matches!(w, ReadOnlyWhy::Grimoire | ReadOnlyWhy::NotANote));
            let missing = usize::from(!std::fs::metadata(gfile::parent_of(&real)).is_ok_and(|m| m.is_dir()));
            match light::files_reach() {
                Some(r) => file_doc(a, &shown, &real, missing, forced, r).map(|(d, w, s)| (d, w, s, missing > 0)),
                None => None,
            }
        }
        _ => read_doc(a, &rel),
    };
    let Some((d, why, stamp, missing)) = got else { return false };
    let b = &mut st(a).bufs[i];
    b.dirs_missing = missing;
    let same_kind = !b.doc.readonly && !d.readonly && b.doc.crlf == d.crlf;
    if same_kind {
        let n = b.doc.buf.len();
        let caret = b.doc.buf.caret();
        textdoc_replace(&mut b.doc, 0, n, d.buf.text(), now_ms());
        let c = caret.min(b.doc.buf.len());
        b.doc.buf.set_caret(c, false);
        b.doc.hist.mark_saved();
    } else {
        let body = b.doc.view.body;
        b.doc = d;
        b.doc.view.body = body;
    }
    b.why = why;
    b.stamp = stamp;
    b.dirty = false;
    b.conflict = false;
    b.asked = false;
    b.edited_at = 0;
    if a.scr == ScreenId::Grimacs && st(a).cur == i {
        g::paint_body(a, true, true);
        let body = st(a).frame.body;
        app_invalidate(a, body, RefreshMode::Ui);
        g::draw_mode(a);
        let m = st(a).frame.mode;
        app_invalidate(a, m, RefreshMode::Ui);
    }
    true
}

/// Buffer `i`'s text written over its file (no question asked here): the stamp taken, the buffer saved, the index
/// told, and its auto-save file removed. False when the write failed.
fn write_buffer(a: &mut App, i: usize) -> bool {
    let b = &st(a).bufs[i];
    if b.doc.readonly {
        return false;
    }
    if matches!(b.loc, Loc::File { .. }) {
        return write_file_buf(a, i);
    }
    // (org-roam's before-save-hook in an Org note: roam: links made id: links, #610)
    if matches!(b.loc, Loc::Note(_)) && b.doc.dialect == Dialect::Org && st(a).config.vars.link_auto_replace {
        crate::roamlinks::roam_links_replace(a, i);
    }
    let Some(abs) = save_abs(a, i) else { return false };
    let b = &st(a).bufs[i];
    let bytes = textdoc_bytes(&b.doc);
    if write_file_atomic(&abs, &bytes) != 0 {
        return false;
    }
    let stamp = stamp_of(&abs);
    let rel = b.rel().to_string();
    let config = if let Loc::Config(n) = &b.loc { Some(n.clone()) } else { None };
    let b = &mut st(a).bufs[i];
    b.stamp = stamp;
    b.dirty = false;
    b.conflict = false;
    b.asked = false;
    b.edited_at = 0;
    b.dirs_missing = false;
    b.saves += 1;
    b.doc.hist.mark_saved();
    if let Some(n) = config {
        if let Some(auto) = config_autosave_of(&n) {
            if std::fs::symlink_metadata(&auto).is_ok_and(|m| m.file_type().is_file()) {
                let _ = std::fs::remove_file(&auto);
            }
        }
        return true;
    }
    roam_note_saved(&rel, b.doc.buf.text());
    if let Some(auto) = roam_autosave_of(&rel) {
        if std::fs::symlink_metadata(&auto).is_ok_and(|m| m.file_type().is_file()) {
            let _ = std::fs::remove_file(&auto);
        }
    }
    true
}

/// Buffer `i`'s text written to its auto-save file `#name#` (the file itself untouched). Its name, or None.
fn write_autosave(a: &mut App, i: usize) -> Option<String> {
    let b = &st(a).bufs[i];
    if let Loc::File { real, .. } = &b.loc {
        let r = light::files_reach()?;
        gfile::autosave_write(real, &textdoc_bytes(&b.doc)).ok()?;
        return Some(gfile::abbreviate(&gfile::autosave_path(real), r));
    }
    if let Loc::Config(n) = &b.loc {
        let auto = config_autosave_of(n)?;
        return (write_file_atomic(&auto, &textdoc_bytes(&b.doc)) == 0).then(|| format!("#{n}#"));
    }
    let auto = roam_autosave_of(b.rel())?;
    (write_file_atomic(&auto, &textdoc_bytes(&b.doc)) == 0).then(|| format!("#{}#", base_name(b.rel())))
}

/// Shutdown, sleep, power, leaving: buffer `i` written when it has edits, unless its file changed on disk (a
/// conflict), whose text then goes to the auto-save file, the buffer kept in conflict to be asked about next time.
/// True when its text is written somewhere.
pub(crate) fn save_quiet(a: &mut App, i: usize) -> bool {
    let b = &st(a).bufs[i];
    if b.kind != Kind::File || !b.dirty || b.lazy {
        return true;
    }
    // (a computer file is written only when a save is asked for: its text goes to its auto-save copy)
    if matches!(b.loc, Loc::File { .. }) {
        return write_autosave(a, i).is_some();
    }
    // (folders are made only when asked: a new file's text stays in its buffer until then)
    if dirs_still_missing(a, i) {
        return false;
    }
    let Some(abs) = save_abs(a, i) else { return false };
    let b = &st(a).bufs[i];
    if b.conflict || stamp_of(&abs) != b.stamp {
        st(a).bufs[i].conflict = true;
        return write_autosave(a, i).is_some();
    }
    write_buffer(a, i)
}

/// Buffer `i` saved, its file looked at first: Some(true) written (or nothing to write), Some(false) not written
/// (it failed, or the question cannot be put now and the auto-save file took the text), None while the changed
/// file's question is up (its answer goes on with `then`).
pub(crate) fn save_asking(a: &mut App, i: usize, then: Then) -> Option<bool> {
    let b = &st(a).bufs[i];
    if b.kind != Kind::File || !b.dirty || b.lazy {
        return Some(true);
    }
    if matches!(b.loc, Loc::File { .. }) {
        return save_file_asking(a, i, then);
    }
    if dirs_still_missing(a, i) {
        if !may_ask(a) {
            return Some(false);
        }
        ask_make_dirs(a, i, then);
        return None;
    }
    let Some(abs) = save_abs(a, i) else { return Some(false) };
    let b = &st(a).bufs[i];
    if b.conflict || stamp_of(&abs) != b.stamp {
        st(a).bufs[i].conflict = true;
        if may_ask(a) {
            ask_conflict(a, i, then);
            return None;
        }
        write_autosave(a, i);
        return Some(false);
    }
    Some(write_buffer(a, i))
}

/// Buffer `i`'s file as a save writes it; a new note's first write makes Notes first when it has gone.
fn save_abs(a: &mut App, i: usize) -> Option<String> {
    if let Loc::Config(name) = &st(a).bufs[i].loc {
        // (the init folder made at its first file's first write)
        let name = name.clone();
        if config_dir_ensure().is_err() {
            return None;
        }
        return config_abs_of(&name);
    }
    if st(a).bufs[i].stamp == (0, 0, 0) && roam_dir_ensure().is_err() {
        return None;
    }
    roam_abs_of(st(a).bufs[i].rel())
}

/// Whether buffer `i` is a new file whose folders are still not there (made since by someone else: no longer).
fn dirs_still_missing(a: &mut App, i: usize) -> bool {
    let b = &mut st(a).bufs[i];
    let there = match &b.loc {
        Loc::File { real, .. } => std::fs::metadata(gfile::parent_of(real)).is_ok_and(|m| m.is_dir()),
        // (the readers' init folder is made at the write)
        Loc::Config(_) => true,
        _ => roam_abs_of(b.rel()).is_some(),
    };
    if b.dirs_missing && there {
        b.dirs_missing = false;
    }
    if !b.dirs_missing && !there && matches!(b.loc, Loc::File { .. }) {
        // (a computer file's folder gone since it was visited: asked about again)
        b.dirs_missing = true;
    }
    b.dirs_missing
}

/// Emacs's question before a new file's folders are made, for buffer `i`.
fn ask_make_dirs(a: &mut App, i: usize, then: Then) {
    let (name, rel) = (st(a).bufs[i].name.clone(), st(a).bufs[i].rel().to_string());
    let shown = match (&st(a).bufs[i].loc, light::files_reach()) {
        (Loc::File { real, .. }, Some(r)) => format!("{}/", gfile::abbreviate(gfile::parent_of(real), r).trim_end_matches('/')),
        _ => note_dir_shown(&rel),
    };
    if st(a).cur != i {
        show(a, i);
    }
    // TRANSLATORS: Grimacs's question (Emacs's words) when a file is saved into folders that are not there: %s is
    // the folder; y makes it (and its parents) and saves, n saves nothing. Keep "(y or n)" as it is. One line of
    // about 1700 px at 44 px.
    let q = cformat!(tr("Directory %s does not exist; create? (y or n)"), shown.as_str());
    open_yn(a, Ask::MakeDirs(name, then), &q);
}

/// The make-folders question's answer: y makes them and writes the buffer, then goes on; n (and C-g) saves nothing.
fn make_dirs_answer(a: &mut App, name: &str, then: Then, yes: bool) {
    let Some(i) = g::buf_index(a, name) else { return };
    if !yes {
        canceled(a);
        return;
    }
    if let (Loc::File { real, .. }, Some(r)) = (st(a).bufs[i].loc.clone(), light::files_reach()) {
        if let Err(at) = gfile::mkdirs(gfile::parent_of(&real), r) {
            echo(a, &cformat!(tr("Couldn't make %s."), gfile::abbreviate(&at, r).as_str()));
            return;
        }
        st(a).bufs[i].dirs_missing = false;
        file_saved_then(a, i, then);
        return;
    }
    let rel = st(a).bufs[i].rel().to_string();
    let dir = rel.rsplit_once('/').map_or("", |(d, _)| d).to_string();
    if !dir.is_empty() && roam_mkdirs(&dir).is_err() {
        // TRANSLATORS: Grimacs's echo area when a folder could not be made (a file in its place, the storage full,
        // or no right to write there): %s is the folder. One line of about 1200 px at 44 px.
        echo(a, &cformat!(tr("Couldn't make %s."), note_dir_shown(&rel).as_str()));
        return;
    }
    st(a).bufs[i].dirs_missing = false;
    if !write_buffer(a, i) {
        echo(a, tr("Not saved"));
        return;
    }
    if then == Then::Nothing {
        echo(a, &cformat!(tr("Wrote %s"), rel.as_str()));
    }
    g::sync_mode_now(a);
    go_on(a, then);
}

/// A save let go at its question (n, or C-g): nothing written, the buffer kept as it is, nothing that was to follow
/// done.
fn canceled(a: &mut App) {
    st(a).kill_skip.clear();
    // TRANSLATORS: Grimacs's echo area (Emacs's words) after n or C-g at the question that makes a new file's folders:
    // nothing was saved. One word, about 400 px at 44 px.
    echo(a, tr("Canceled"));
}

// ---- files on a computer (docs/GRIMACS.md 2.11) ----

/// A computer file's auto-save copy is written this long after typing stops (Emacs's auto-save-timeout).
pub(crate) const AUTOSAVE_COPY_MS: u32 = 30_000;

/// The folder a file prompt starts at (and relative paths and `file:` links go from), as shown (with `~`, ending in
/// `/`) and as an absolute path: the folder of the file in front as its path was typed (a linked folder stays the
/// link, as Emacs's default-directory), a note's folder in Notes, dread's folder, else home.
pub(crate) fn prompt_dir(a: &mut App, r: &'static dyn gfile::FileReach) -> (String, String) {
    let b = cur(a);
    let real = match (&b.loc, b.kind) {
        (Loc::File { shown, real }, Kind::File) => gfile::expand(gfile::parent_of(shown), r.home(), r).unwrap_or_else(|_| gfile::parent_of(real).to_string()),
        (Loc::Note(rel), Kind::File) => {
            let notes = r.canonical(&roam_dir()).unwrap_or_else(roam_dir);
            match rel.rsplit_once('/') {
                Some((f, _)) => format!("{notes}/{f}"),
                None => notes,
            }
        }
        _ => match crate::dread::dread_real_dir(b, r) {
            Some(d) => d,
            // (no file in front: the init file's default-directory when it is a folder there, else home)
            None => st(a)
                .config
                .vars
                .default_directory
                .clone()
                .and_then(|d| gfile::expand(&d, r.home(), r).ok())
                .filter(|p| gfile::is_dir(p))
                .unwrap_or_else(|| r.home().to_string()),
        },
    };
    let shown = gfile::abbreviate(&real, r);
    let shown = if shown.ends_with('/') { shown } else { format!("{shown}/") };
    (shown, real)
}

/// A file prompt opened at the folder in front (C-x C-f, M-x make-directory, C-x d on a computer), M-p
/// and M-n going through the computer files visited lately.
pub(crate) fn open_path_mini(a: &mut App, ask: Ask, prompt: &str, r: &'static dyn gfile::FileReach) {
    let (shown, real) = prompt_dir(a, r);
    open_mini(a, ask, prompt, "", Vec::new(), false);
    let hist = st(a).ini.recent.iter().filter(|v| !recent_ok(v)).cloned().collect();
    let s = st(a);
    let touch = s.touch;
    mini_open_path(&mut s.mini, prompt, &shown, &real, r, hist, touch);
    g::redraw_over(a, false);
}

/// A typed path visited on a computer (C-x C-f's answer, evil's `:e`, a `file:` link): a folder is listed in
/// dread; a note is visited as a note; a file of Grimoire's data folder opens read only; any other file is visited
/// (made at its first save). False, with the echo saying why, when nothing opens.
pub(crate) fn visit_path(a: &mut App, typed: &str, dir: &str, r: &'static dyn gfile::FileReach, place: Place) -> bool {
    match gfile::locate(typed, dir, r) {
        Err(gfile::Refusal::OtherUser(u)) => {
            // TRANSLATORS: Grimacs's echo area on a computer when a path starts with ~name (another user's home
            // folder, which Grimacs never opens): %s is the name. One line of about 1300 px at 44 px.
            echo(a, &cformat!(tr("~%s: other users' folders are not opened."), u.as_str()));
            false
        }
        Err(gfile::Refusal::BadPath) => {
            echo(a, tr("Couldn't open file."));
            false
        }
        Ok(gfile::Located::Folder { real, .. }) => crate::dread::dread_open_real(a, &real),
        Ok(gfile::Located::Note(rel)) => visit(a, &rel, place),
        Ok(gfile::Located::ReadOnly { shown, real, notes }) => {
            let why = if notes { ReadOnlyWhy::NotANote } else { ReadOnlyWhy::Grimoire };
            visit_file(a, &shown, &real, 0, Some(why), place)
        }
        Ok(gfile::Located::File { shown, real, missing }) => visit_file(a, &shown, &real, missing, None, place),
    }
}

/// The buffer visiting the computer file at `real`, if one does (two names of one file share it).
fn buffer_of_real(a: &mut App, real: &str, r: &dyn gfile::FileReach) -> Option<usize> {
    st(a).bufs.iter().position(|b| b.kind == Kind::File && matches!(&b.loc, Loc::File { real: x, .. } if gfile::same_file(x, real, r)))
}

/// A computer file visited: its buffer when one has it, else a new one read through gfile::open_text, read only
/// with `forced` (a file of the data folder). False, with the echo saying why, when it does not open.
fn visit_file(a: &mut App, shown: &str, real: &str, missing: usize, forced: Option<ReadOnlyWhy>, place: Place) -> bool {
    let Some(r) = light::files_reach() else { return false };
    let fresh = buffer_of_real(a, real, r).is_none();
    let i = match buffer_of_real(a, real, r) {
        Some(i) => i,
        None => {
            let Some((d, why, stamp)) = file_doc(a, shown, real, missing, forced, r) else { return false };
            if !make_room(a) {
                return false;
            }
            let name = file_buffer_name(a, shown);
            let (mode, _) = crate::grimacsrun::mode_of(a, base_name(shown));
            let loc = Loc::File { shown: shown.to_string(), real: real.to_string() };
            st(a).bufs.push(Buffer { name, loc, doc: d, why, stamp, dirs_missing: missing > 0, mode, ..Default::default() });
            let i = st(a).bufs.len() - 1;
            file_notices(a, i);
            i
        }
    };
    if forced.is_none() {
        recent_push_file(a, shown);
    }
    made_and_shown(a, i, fresh, place)
}

/// A file of the init folder visited on a computer (C-c I, a *Warnings* line): as C-x C-f visits it, whatever
/// grimacs-file-reach says; a missing init folder is made, mode 0700, at the file's first save.
pub(crate) fn visit_init_file(a: &mut App, shown: &str, place: Place) -> bool {
    let Some(r) = light::files_reach() else { return false };
    visit_path(a, shown, r.home(), r, place)
}

/// A file of the init folder visited on a machine without a files reach (`/grimacs/init.el`): read through
/// config_abs_of; a missing one is an empty buffer, written by the 2 s write as a note is (config_dir_ensure making
/// the folder).
pub(crate) fn visit_config(a: &mut App, file: &str, place: Place) -> bool {
    let existing = st(a).bufs.iter().position(|b| b.kind == Kind::File && b.loc == Loc::Config(file.to_string()));
    let i = match existing {
        Some(i) => i,
        None => {
            let Some(abs) = config_abs_of(file) else {
                echo(a, tr("Couldn't open file."));
                return false;
            };
            let stamp = stamp_of(&abs);
            let (mode, dialect) = gfile::mode_of(file);
            let doc = if stamp == (0, 0, 0) {
                textdoc_open(b"", dialect, true)
            } else if stamp.0 > TEXT_MAX as u64 {
                echo(a, tr("File too large to open."));
                return false;
            } else {
                let Some(bytes) = read_file_max(&abs, TEXT_MAX) else {
                    echo(a, tr("Couldn't open file."));
                    return false;
                };
                textdoc_open(&bytes, dialect, true)
            };
            let Some((d, why)) = doc else {
                echo(a, tr("File too large to open."));
                return false;
            };
            if !make_room(a) {
                return false;
            }
            let name = unique_name(a, file);
            st(a).bufs.push(Buffer { name, loc: Loc::Config(file.to_string()), doc: d, why, stamp, mode, ..Default::default() });
            st(a).bufs.len() - 1
        }
    };
    made_and_shown(a, i, existing.is_none(), place)
}

/// A bookmark jumped to by its name (bookmark-jump's step): false when there is none.
pub(crate) fn bookmark_jump_named(a: &mut App, name: &str) -> bool {
    let bm = st(a).ini.bookmarks.iter().find(|b| b.2 == name).cloned();
    match bm {
        Some((off, rel, _)) => {
            visit_entry(a, &rel, Place::At(off));
            true
        }
        None => {
            // TRANSLATORS: Grimacs's echo area (Emacs's words) when a bookmark named by a command of the init file's
            // is not there: %s is its name. One line of about 900 px at 44 px.
            echo(a, &cformat!(tr("Invalid bookmark %s"), name));
            false
        }
    }
}

/// A computer file's buffer name: the file's name; when a buffer has it already, `name<folder>` (uniquify's style),
/// then `<2>`, `<3>`... as unique_name adds.
fn file_buffer_name(a: &mut App, shown: &str) -> String {
    let name = base_name(shown.trim_end_matches('/'));
    if g::buf_index(a, name).is_none() {
        return name.to_string();
    }
    let folder = base_name(gfile::parent_of(shown));
    unique_name(a, &format!("{name}<{folder}>"))
}

/// A computer file read for a buffer (docs/GRIMACS.md 2.11), or the echo saying why it does not open: its doc, why
/// it is read only, and its stamp.
fn file_doc(a: &mut App, shown: &str, real: &str, missing: usize, forced: Option<ReadOnlyWhy>, r: &'static dyn gfile::FileReach) -> Option<(TextDoc, ReadOnlyWhy, Stamp)> {
    use gfile::{OpenNote, OpenRefused};
    let f = match gfile::open_text(real, missing, r) {
        Ok(f) => f,
        Err(e) => {
            let t = match e {
                // TRANSLATORS: Grimacs's echo area on a computer for a file whose bytes are not on this computer yet
                // (a cloud file): %s is its path. One line of about 1300 px at 44 px.
                OpenRefused::OnlineOnly => cformat!(tr("%s is online only: download it first."), shown),
                // TRANSLATORS: Grimacs's echo area on a computer for a path that is no file Grimacs can open (a
                // device, a pipe, a socket): %s is its path. One line of about 1100 px at 44 px.
                OpenRefused::NotRegular => cformat!(tr("%s is not a regular file."), shown),
                OpenRefused::TooLarge => tr("File too large to open.").to_string(),
                // TRANSLATORS: Grimacs's echo area (Emacs's words) on a computer when a file is there but the account
                // may not read it. One line of about 1000 px at 44 px.
                OpenRefused::Unreadable => tr("File exists, but cannot be read").to_string(),
                // TRANSLATORS: Grimacs's echo area on a computer for a file that is not text (a picture, a program):
                // %s is its path. One line of about 1000 px at 44 px.
                OpenRefused::NotText => cformat!(tr("%s is not a text file."), shown),
            };
            echo(a, &t);
            return None;
        }
    };
    let (_, dialect) = gfile::mode_of(base_name(shown));
    let writable = forced.is_none() && matches!(f.note, OpenNote::None | OpenNote::New);
    let Some((d, why)) = textdoc_open(&f.bytes, dialect, writable) else {
        echo(a, tr("File too large to open."));
        return None;
    };
    // (saving would change it first; then the data folder's; then the file's own reasons)
    let why = match why {
        ReadOnlyWhy::Asked => forced.unwrap_or(match f.note {
            OpenNote::HardLinks => ReadOnlyWhy::HardLinks,
            OpenNote::OtherOwner => ReadOnlyWhy::OtherOwner,
            _ => ReadOnlyWhy::WriteProtected,
        }),
        w => w,
    };
    Some((d, why, f.stamp))
}

/// What a computer file's buffer says as it opens (docs/GRIMACS.md 2.11): why it is read only, `(New file)` and the
/// folders' hint, an auto-save copy newer than the file, another Emacs's lock.
fn file_notices(a: &mut App, i: usize) {
    let b = &st(a).bufs[i];
    let Loc::File { shown, real } = b.loc.clone() else { return };
    let (why, stamp, missing, name) = (b.why, b.stamp, b.dirs_missing, b.name.clone());
    let new = stamp == (0, 0, 0);
    match why {
        // TRANSLATORS: Grimacs's echo area on a computer for a file in Grimoire's own data folder that is not in
        // Notes: it opens read only. One line of about 1100 px at 44 px.
        ReadOnlyWhy::Grimoire => echo(a, tr("Grimoire's own files open read only.")),
        // TRANSLATORS: Grimacs's echo area on a computer for a file in Notes that is no note (not .org or .md, or a
        // name Notes does not take): it opens read only. One line of about 1300 px at 44 px.
        ReadOnlyWhy::NotANote => echo(a, tr("Inside Grimoire's folder, Grimacs edits notes only.")),
        // TRANSLATORS: Grimacs's echo area on a computer for a file with more than one name (hard links), which a
        // save would split: %s is its path. One line of about 1500 px at 44 px.
        ReadOnlyWhy::HardLinks => echo(a, &cformat!(tr("%s has other names (hard links): opened read only."), shown.as_str())),
        // TRANSLATORS: Grimacs's echo area on a computer for a file that belongs to another user account: %s is its
        // path. One line of about 1500 px at 44 px.
        ReadOnlyWhy::OtherOwner => echo(a, &cformat!(tr("%s belongs to another user: opened read only."), shown.as_str())),
        // TRANSLATORS: Grimacs's echo area (Emacs's words) on a computer for a new file in a folder the account may not
        // write. One line of about 1300 px at 44 px.
        ReadOnlyWhy::WriteProtected if new => echo(a, tr("File not found and directory write-protected")),
        // TRANSLATORS: Grimacs's echo area (Emacs's words) on a computer for a file the account may not write. One
        // line of about 900 px at 44 px.
        ReadOnlyWhy::WriteProtected => echo(a, tr("Note: file is write protected")),
        ReadOnlyWhy::NotUtf8 | ReadOnlyWhy::Controls | ReadOnlyWhy::MixedEndings => {
            echo(a, &cformat!(tr("%s opened read only: saving would change it."), name.as_str()));
        }
        _ => {}
    }
    if why != ReadOnlyWhy::No {
        return;
    }
    let auto = gfile::stamp(&gfile::autosave_path(&real));
    if auto != (0, 0, 0) && (new || auto.1 > stamp.1) {
        echo(a, &cformat!(tr("%s has auto save data; consider M-x recover-this-file"), name.as_str()));
    } else if new {
        echo(a, tr("(New file)"));
        if missing {
            echo(a, tr("Use M-x make-directory RET RET to create the directory and its parents"));
        }
        return;
    }
    lock_warning(a, i);
}

/// Another Emacs's lock on buffer `i`'s computer file (`.#name` beside it): the echo says so (Grimacs makes no lock
/// of its own).
pub(crate) fn lock_warning(a: &mut App, i: usize) {
    let Some(Loc::File { shown, real }) = st(a).bufs.get(i).map(|b| b.loc.clone()) else { return };
    if let Some(who) = gfile::lock_owner(&real) {
        // TRANSLATORS: Grimacs's echo area on a computer when Emacs itself has the file open (its lock file .#name
        // is there): the first %s is the file's path, the second the user and computer that hold it (user@host).
        // One line of about 1700 px at 44 px.
        echo(a, &cformat!(tr("%s is locked by %s (another Emacs): edits may clash."), shown.as_str(), who.as_str()));
    }
}

/// A computer file put first in the recent list (its path as shown, with `~`).
fn recent_push_file(a: &mut App, shown: &str) {
    if !line_ok(shown) || shown.is_empty() {
        return;
    }
    let max = st(a).config.vars.recentf_max.min(RECENT_MAX);
    let r = &mut st(a).ini.recent;
    r.retain(|x| x != shown);
    r.insert(0, shown.to_string());
    r.truncate(max);
}

/// A computer file's save (docs/GRIMACS.md 2.11, steps 1 and 2): its path looked up again, the file looked at;
/// then file_save_steps. Some(true) written, Some(false) not (the echo says why), None while a question is up (its
/// answer goes on with `then`).
fn save_file_asking(a: &mut App, i: usize, then: Then) -> Option<bool> {
    let Some(r) = light::files_reach() else { return Some(false) };
    let Loc::File { shown, real } = st(a).bufs[i].loc.clone() else { return Some(false) };
    let now = gfile::expand(&shown, r.home(), r).ok().and_then(|l| gfile::real_of(&l, r)).map(|(p, _)| p);
    if !now.is_some_and(|p| gfile::same_file(&p, &real, r)) {
        // TRANSLATORS: Grimacs's echo area on a computer when a file's path leads somewhere else since it was opened
        // (a link changed), so the save writes nothing: %s is the path. The edits stay in the buffer. One line of
        // about 1500 px at 44 px.
        echo(a, &cformat!(tr("%s now names another file: not saved."), shown.as_str()));
        write_autosave(a, i);
        return Some(false);
    }
    let b = &st(a).bufs[i];
    if b.conflict || gfile::stamp(&real) != b.stamp {
        st(a).bufs[i].conflict = true;
        if may_ask(a) {
            ask_conflict(a, i, then);
            return None;
        }
        write_autosave(a, i);
        return Some(false);
    }
    file_save_steps(a, i, then)
}

/// The init folder (`~/.grimacs.d`) made, mode 0700, at the first save of a file in it (C-c I's starter): no
/// question, as Emacs makes its own folder.
fn init_folder_made(a: &mut App, i: usize) {
    let Some(r) = light::files_reach() else { return };
    let s = st(a);
    let (Loc::File { real, .. }, crate::grimacsinit::InitDir::Home(d)) = (s.bufs[i].loc.clone(), s.config.env.dir.clone()) else { return };
    let d = d.trim_end_matches('/');
    let canon = format!("{}/{}", r.canonical(gfile::parent_of(d)).unwrap_or_else(|| gfile::parent_of(d).to_string()).trim_end_matches('/'), base_name(d));
    if gfile::parent_of(&real) == canon && !gfile::exists(&canon) && gfile::mkdir_private(&canon).is_ok() {
        st(a).bufs[i].dirs_missing = false;
    }
}

/// A computer file's save from step 3: its missing folders asked about, its backup kept (or asked about), then it
/// is written.
fn file_save_steps(a: &mut App, i: usize, then: Then) -> Option<bool> {
    init_folder_made(a, i);
    if dirs_still_missing(a, i) {
        if !may_ask(a) {
            write_autosave(a, i);
            return Some(false);
        }
        ask_make_dirs(a, i, then);
        return None;
    }
    if !backup_once(a, i) {
        if !may_ask(a) {
            write_autosave(a, i);
            return Some(false);
        }
        let name = st(a).bufs[i].name.clone();
        let shown = match &st(a).bufs[i].loc {
            Loc::File { shown, .. } => shown.clone(),
            _ => String::new(),
        };
        // TRANSLATORS: Grimacs's question (Emacs's words) when the copy of a file from before its first save (name~)
        // cannot be written: %s is the file's path; y saves it without that copy. Keep "(y or n)" as it is. One line
        // of about 1700 px at 44 px.
        open_yn(a, Ask::Backup(name, then), &cformat!(tr("Couldn't keep a backup of %s; save anyway? (y or n)"), shown.as_str()));
        return None;
    }
    Some(write_file_buf(a, i))
}

/// A computer file's save gone on after a question (its folders made, a changed file's or a backup's yes): the
/// rest of its steps, then what was to follow.
fn file_saved_then(a: &mut App, i: usize, then: Then) {
    let shown = match &st(a).bufs[i].loc {
        Loc::File { shown, .. } => shown.clone(),
        _ => String::new(),
    };
    match file_save_steps(a, i, then) {
        None | Some(false) => return,
        Some(true) => {
            if then == Then::Nothing {
                echo(a, &cformat!(tr("Wrote %s"), shown.as_str()));
            }
            if then == Then::SaveAll {
                st(a).saved_some += 1;
            }
            g::sync_mode_now(a);
        }
    }
    go_on(a, then);
}

/// Before a computer file's first overwrite in this run, its bytes from before kept as a backup (Emacs's
/// make-backup-files; docs/GRIMACS.md 2.11, step 4): `name~` beside it (or in the folder backup-directory-alist
/// names), with the file's permission bits. True when kept or none is due (a new file, one kept already this run);
/// false when it could not be.
fn backup_once(a: &mut App, i: usize) -> bool {
    let Some(r) = light::files_reach() else { return true };
    let backups = st(a).backups.clone();
    let b = &st(a).bufs[i];
    let Loc::File { real, .. } = &b.loc else { return true };
    if b.backed_up || b.stamp == (0, 0, 0) || !backups.on {
        return true;
    }
    let real = real.clone();
    let dir = backups.dir;
    // (backup-directory-alist's folder made when it is missing, mode 0700, as Emacs makes it; never inside the data
    // folder)
    if let Some(d) = dir.as_deref().filter(|d| std::fs::symlink_metadata(d).is_err()) {
        if gfile::real_of(d, r).is_some_and(|(rd, _)| !gfile::inside_data(&rd, r)) && gfile::mkdirs(d, r).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
            }
        }
    }
    let bak = gfile::backup_path(&real, dir.as_deref());
    let kept = gfile::backup_ok(&bak) && read_file_max(&real, gfile::BACKUP_MAX).is_some_and(|bytes| gfile::write_beside(&bak, &bytes, gfile::mode_bits(&real), r).is_ok());
    if kept {
        st(a).bufs[i].backed_up = true;
    }
    kept
}

/// A computer file's buffer written (docs/GRIMACS.md 2.11, steps 5 to 10): write_beside with the file's permission
/// bits; then its stamp, the buffer clean, the auto-save copy removed. On a failure the echo says why, the file is as
/// it was, and the text goes to the auto-save copy.
fn write_file_buf(a: &mut App, i: usize) -> bool {
    let Some(r) = light::files_reach() else { return false };
    let b = &st(a).bufs[i];
    let Loc::File { shown, real } = b.loc.clone() else { return false };
    let bytes = textdoc_bytes(&b.doc);
    if let Err(e) = gfile::write_beside(&real, &bytes, gfile::mode_bits(&real), r) {
        let t = match gfile::WriteErr::of(&e) {
            // TRANSLATORS: Grimacs's echo area on a computer when a save is refused: %s is the file's path. One line of
            // about 1300 px at 44 px.
            gfile::WriteErr::Denied => cformat!(tr("Couldn't save %s: permission denied."), shown.as_str()),
            // TRANSLATORS: Grimacs's echo area on a computer when the disk has no room for a save: %s is the file's
            // path. One line of about 1300 px at 44 px.
            gfile::WriteErr::Full => cformat!(tr("Couldn't save %s: the disk is full."), shown.as_str()),
            // TRANSLATORS: Grimacs's echo area on a computer when a save fails: the first %s is the file's path, the
            // second the system's own words (in English). One line of about 1700 px at 44 px.
            gfile::WriteErr::Other(t) => cformat!(tr("Couldn't save %s: %s."), shown.as_str(), t.as_str()),
        };
        write_autosave(a, i);
        echo(a, &t);
        return false;
    }
    let stamp = gfile::stamp(&real);
    let b = &mut st(a).bufs[i];
    b.stamp = stamp;
    b.dirty = false;
    b.conflict = false;
    b.asked = false;
    b.edited_at = 0;
    b.dirs_missing = false;
    b.saves += 1;
    b.doc.hist.mark_saved();
    gfile::autosave_remove(&real);
    true
}

/// M-x make-directory: `Make directory: ` at the folder in front (the path prompt on a computer; a folder in Notes
/// on a reader), so that RET makes the folder of a new file and its parents.
fn make_directory(a: &mut App) {
    if let Some(r) = light::files_reach() {
        // TRANSLATORS: Grimacs's M-x make-directory prompt on a computer: a folder's path follows it (~ the home
        // folder). About 500 px at 44 px.
        open_path_mini(a, Ask::MakeDirectory, tr("Make directory: "), r);
        return;
    }
    let b = cur(a);
    let dir = match b.rel().rsplit_once('/') {
        Some((f, _)) if b.kind == Kind::File => format!("{f}/"),
        _ => String::new(),
    };
    // TRANSLATORS: Grimacs's M-x make-directory prompt: a folder's path in Notes, "~/" standing for the Notes folder
    // (keep it), as C-x C-f's prompt has it. About 700 px at 44 px.
    open_mini(a, Ask::MakeDirectory, tr("Make directory: ~/"), &dir, Vec::new(), false);
}

/// make-directory's answer: the folder and its parents made (on a reader, inside Notes only, as roam_mkdirs makes
/// them); one that is there already said so.
fn make_directory_answer(a: &mut App, text: &str) {
    let Some(r) = light::files_reach() else {
        let rel = text.trim().trim_end_matches('/');
        if rel.is_empty() || roam_mkdirs(rel).is_err() {
            echo(a, &cformat!(tr("Couldn't make %s."), format!("~/{rel}/").as_str()));
        }
        return;
    };
    let (_, dir) = prompt_dir(a, r);
    let made = match gfile::expand(text, &dir, r) {
        Ok(lexical) => match gfile::real_of(&lexical, r) {
            Some((_, 0)) => {
                // TRANSLATORS: Grimacs's echo area when M-x make-directory names a folder or file that is there
                // already: %s is its path. One line of about 800 px at 44 px.
                let shown = gfile::abbreviate(&lexical, r);
                let shown = if std::fs::metadata(&lexical).is_ok_and(|m| m.is_dir()) && !shown.ends_with('/') { format!("{shown}/") } else { shown };
                echo(a, &cformat!(tr("%s exists."), shown.as_str()));
                return;
            }
            Some((real, _)) if gfile::inside_data(&real, r) => {
                // (inside the data folder: Notes's own rules, nowhere else)
                let notes = r.canonical(&roam_dir()).unwrap_or_else(roam_dir);
                gfile::strip_folder(&real, &notes, r.fold_case()).is_some_and(|rel| !rel.is_empty() && roam_mkdirs(rel).is_ok())
            }
            Some((real, _)) => gfile::mkdirs(&real, r).is_ok(),
            None => false,
        },
        Err(gfile::Refusal::OtherUser(u)) => {
            echo(a, &cformat!(tr("~%s: other users' folders are not opened."), u.as_str()));
            return;
        }
        Err(_) => false,
    };
    if !made {
        echo(a, &cformat!(tr("Couldn't make %s."), text));
    }
}

/// The app quitting with computer files modified (grimacs_quit_veto): Emacs's yes-or-no, Grimacs brought to the
/// front for it.
pub(crate) fn ask_quit_anyway(a: &mut App) {
    if st(a).ask == Ask::QuitAnyway && st(a).mini.open {
        return;
    }
    if st(a).mini.open {
        mini_finish(a, MiniEnd::Quit);
    }
    open_yes_or_no(a, Ask::QuitAnyway, tr("Modified buffers exist; exit anyway? (yes or no) "), exit_yn());
}

/// The same question with use-short-answers (the init file's): y or n.
fn exit_yn() -> &'static str {
    // TRANSLATORS: Grimacs's question on C-x C-c when notes still have unsaved edits, as "Modified buffers exist; exit
    // anyway? (yes or no) " is, when the init file sets use-short-answers: y leaves, n stays. Keep "(y or n)" and the
    // answers y and n as they are. One line of about 1700 px at 44 px.
    tr("Modified buffers exist; exit anyway? (y or n) ")
}

/// Every buffer with edits saved (a changed file asked about, one at a time). True when nothing waits on a
/// question; C-x s says how many were written.
pub(crate) fn save_all_asking(a: &mut App, then: Then) -> bool {
    let mut n = 0;
    for i in 0..st(a).bufs.len() {
        let b = &st(a).bufs[i];
        if b.kind != Kind::File || !b.dirty || b.lazy {
            continue;
        }
        if matches!(b.loc, Loc::File { .. }) {
            if then != Then::SaveAll {
                // (Back and leaving: a computer file's edits to its auto-save copy, the buffer kept modified)
                write_autosave(a, i);
                continue;
            }
            let name = b.name.clone();
            if st(a).kill_skip.contains(&name) {
                continue;
            }
            // (C-x s: each computer file asked about, as save-some-buffers asks)
            if !may_ask(a) {
                continue;
            }
            let shown = match &st(a).bufs[i].loc {
                Loc::File { shown, .. } => shown.clone(),
                _ => String::new(),
            };
            st(a).saved_some += n;
            open_yn(a, Ask::SaveSome(name), &cformat!(tr("Save file %s? (y or n)"), shown.as_str()));
            return false;
        }
        match save_asking(a, i, then) {
            None => return false,
            Some(true) => n += 1,
            Some(false) => {}
        }
    }
    if then == Then::SaveAll {
        st(a).kill_skip.clear();
        let n = n + std::mem::take(&mut st(a).saved_some);
        // TRANSLATORS: Grimacs's echo area after C-x s (save-some-buffers): %d the notes written. One line of about
        // 800 px at 44 px.
        echo(a, &cformat!(ng_("Saved %d buffer", "Saved %d buffers", n as i64), n as i32));
    }
    g::sync_mode_now(a);
    true
}

/// The changed file's question for buffer `i`.
fn ask_conflict(a: &mut App, i: usize, then: Then) {
    let name = st(a).bufs[i].name.clone();
    if st(a).cur != i {
        let s = st(a);
        s.cur = i;
        s.shown += 1;
        let n = s.shown;
        s.bufs[i].shown = n;
        // (insert or visual state never goes on in another buffer: its undo stamp is the first one's)
        s.evil.shown();
    }
    // TRANSLATORS: Grimacs's question (Emacs's y-or-n) when a note with unsaved edits was changed by another
    // program: %s is its name; y writes the edits over the file, n keeps them in an auto-save file. Keep "(y or n)"
    // as it is. One line of about 1700 px at 44 px.
    let q = cformat!(tr("%s changed on disk; save anyway? (y or n)"), name.as_str());
    open_yn(a, Ask::Conflict(name, then), &q);
}

/// What follows a save that had to ask.
fn go_on(a: &mut App, then: Then) {
    match then {
        Then::Nothing => {}
        Then::SaveAll => {
            save_all_asking(a, Then::SaveAll);
        }
        Then::Leave => {
            if save_all_asking(a, Then::Leave) {
                g::grimacs_leave_now(a);
            }
        }
        Then::Finish => finish_capture(a),
        Then::Kill => kill_next(a),
    }
}

// ---- C-x C-c ----

/// C-x C-c (save-buffers-kill-terminal): with no unsaved edits, Grimacs is left at once, back to where it was opened
/// from; else each buffer with edits is asked about as save-some-buffers asks ("Save file %s? (y or n)"), and when
/// some stay unsaved, "Modified buffers exist; exit anyway? (yes or no)": yes lets their edits go and leaves, no
/// stays. C-g at any question stays, nothing let go.
pub(crate) fn save_buffers_kill(a: &mut App) {
    st(a).kill_skip.clear();
    kill_next(a);
}

/// The file buffers with unsaved edits, in order.
fn unsaved(a: &mut App) -> Vec<usize> {
    st(a).bufs.iter().enumerate().filter(|(_, b)| b.kind == Kind::File && b.dirty && !b.lazy).map(|(i, _)| i).collect()
}

/// C-x C-c's next step: the next buffer with edits not yet asked about, or the question about those left unsaved, or
/// Grimacs left.
fn kill_next(a: &mut App) {
    let left = unsaved(a);
    let s = st(a);
    let next = left.iter().copied().find(|&i| !s.kill_skip.contains(&s.bufs[i].name));
    if let Some(i) = next {
        let (name, rel) = (st(a).bufs[i].name.clone(), st(a).bufs[i].rel().to_string());
        let rel = match &st(a).bufs[i].loc {
            Loc::File { shown, .. } => shown.clone(),
            _ => rel,
        };
        // TRANSLATORS: Grimacs's question on C-x C-c (Emacs's save-some-buffers) for a note with unsaved edits: %s is
        // its path in Notes (a computer file's, with ~ for home); y saves it, n leaves it unsaved. Keep "(y or n)" as
        // it is. One line of about 1700 px at 44 px.
        let q = cformat!(tr("Save file %s? (y or n)"), rel.as_str());
        open_yn(a, Ask::SaveKill(name), &q);
        return;
    }
    if left.is_empty() {
        st(a).kill_skip.clear();
        g::grimacs_leave_now(a);
        return;
    }
    // TRANSLATORS: Grimacs's question on C-x C-c when notes still have unsaved edits (Emacs's words): yes leaves
    // Grimacs and the edits are lost, no stays. Keep "(yes or no)" and the answers yes and no as they are. One line of
    // about 1700 px at 44 px.
    open_yes_or_no(a, Ask::KillAnyway, tr("Modified buffers exist; exit anyway? (yes or no) "), exit_yn());
}

/// A yes-or-no question (Emacs's yes-or-no-p): its rows `no` (first, so RET alone answers no) and `yes`, and what is
/// typed taken as it is, so only `yes` typed whole (or its row picked) answers yes; `y` is asked again. With the init
/// file's use-short-answers, a y-or-n asking `short` instead, its y taken as yes and its n as no.
pub(crate) fn open_yes_or_no(a: &mut App, ask: Ask, prompt: &str, short: &str) {
    if st(a).config.vars.short_answers {
        open_yn(a, ask, short);
        st(a).mini.short = true;
        return;
    }
    let cands = vec![Cand { text: "no".into(), note: String::new(), arg: 0 }, Cand { text: "yes".into(), note: String::new(), arg: 1 }];
    open_mini(a, ask, prompt, "", cands, false);
    st(a).mini.yes_no = true;
}

/// The yes-or-no's answer: yes lets every unsaved buffer's edits go (the buffers killed) and leaves; no stays; any
/// other answer asks again.
fn kill_anyway(a: &mut App, text: &str) {
    match text.trim() {
        "yes" => {
            for i in unsaved(a).into_iter().rev() {
                kill_at(a, i);
            }
            st(a).kill_skip.clear();
            g::grimacs_leave_now(a);
        }
        "no" => st(a).kill_skip.clear(),
        _ => kill_next(a),
    }
}

/// The autosave and the butterfly's flash, from grimacs_tick.
pub(crate) fn tick(a: &mut App, now: u32) {
    let s = st(a);
    if s.butterfly_at != 0 && (now.wrapping_sub(s.butterfly_at) as i32) >= 0 {
        s.butterfly_at = 0;
        g::draw_all(a);
        app_invalidate_all(a, RefreshMode::Clean);
        // TRANSLATORS: Grimacs's M-x butterfly, its last line (a joke on Emacs's: the screen has just flashed clean).
        // One line of about 1200 px at 44 px.
        echo(a, tr("The ink has been flipped, bit by bit."));
    }
    // node-find's rows as the index grows
    if st(a).mini.open && matches!(st(a).ask, Ask::NodeFind(_) | Ask::NodeInsert(..)) {
        let gen = roam_generation();
        if gen != st(a).roam_gen {
            node_cands(a);
        }
    }
    // (a computer file's edits go to its auto-save copy AUTOSAVE_COPY_MS after typing paused, one buffer a tick:
    // the file itself is written only when a save is asked for)
    let v = st(a).config.vars.clone();
    let idle = |b: &Buffer, ms: u32| b.edited_at != 0 && now.wrapping_sub(b.edited_at) >= ms && (now.wrapping_sub(b.edited_at) as i32) >= 0;
    // (auto-save-visited-mode: a computer file written after the interval too, unless it would ask something)
    if v.auto_save_visited && !st(a).mini.open {
        let due = st(a).bufs.iter().position(|b| {
            b.kind == Kind::File && b.dirty && !b.conflict && !b.dirs_missing && !b.doc.readonly && idle(b, v.auto_save_visited_ms) && matches!(&b.loc, Loc::File { real, .. } if gfile::stamp(real) == b.stamp)
        });
        if let Some(i) = due {
            st(a).bufs[i].edited_at = 0;
            // (a timed save never asks: when the backup cannot be kept, the file waits for C-x C-s, which asks)
            if !backup_once(a, i) {
                write_autosave(a, i);
                let shown = match &st(a).bufs[i].loc {
                    Loc::File { shown, .. } => shown.clone(),
                    _ => String::new(),
                };
                // TRANSLATORS: Grimacs's echo area when auto-save-visited-mode would write a file outside Notes but
                // the copy of it from before (name~) cannot be kept: %s is the file's path; C-x C-s asks whether to
                // save it anyway (keep C-x C-s as it is). One line of about 1700 px at 44 px.
                echo(a, &cformat!(tr("Couldn't keep a backup of %s: not saved (C-x C-s asks)"), shown.as_str()));
                return;
            }
            if save_asking(a, i, Then::Nothing) == Some(true) {
                g::sync_mode_now(a);
            }
            return;
        }
    }
    let copy = st(a).bufs.iter().position(|b| b.kind == Kind::File && b.dirty && matches!(b.loc, Loc::File { .. }) && idle(b, v.auto_save_timeout_ms));
    if let Some(i) = copy {
        if v.auto_save_default {
            write_autosave(a, i);
        }
        st(a).bufs[i].edited_at = 0;
        return;
    }
    // the autosave: 2 s after typing paused, one buffer a tick, never while something is asked
    if st(a).mini.open {
        return;
    }
    let due = st(a).bufs.iter().position(|b| b.kind == Kind::File && b.dirty && !b.dirs_missing && matches!(b.loc, Loc::Note(_) | Loc::Config(_)) && idle(b, SAVE_IDLE_MS));
    let Some(i) = due else { return };
    let b = &st(a).bufs[i];
    if b.conflict && b.asked {
        // (asked and left: its text kept in the auto-save file until it is shown again)
        write_autosave(a, i);
        st(a).bufs[i].edited_at = 0;
        return;
    }
    match crate::roamlinks::roam_links_idle(|| save_asking(a, i, Then::Nothing)) {
        None => {}
        Some(true) => g::sync_mode_now(a),
        Some(false) => st(a).bufs[i].edited_at = now.wrapping_add(SAVE_RETRY_MS - SAVE_IDLE_MS) | 1,
    }
}

// ---- the text's size ----

/// Grimacs's text size by default, in percent of the body's (smaller than a text note's: #550), and its bounds.
pub(crate) const TEXT_SCALE_DEFAULT: u16 = 85;
pub(crate) const TEXT_SCALE_MIN: u16 = 50;
pub(crate) const TEXT_SCALE_MAX: u16 = 200;

/// The text's size now, in percent (grimacs.ini's `zoom=`, else the default).
pub(crate) fn text_scale_pct(ini: &Ini) -> u16 {
    if ini.zoom == 0 {
        TEXT_SCALE_DEFAULT
    } else {
        ini.zoom
    }
}

/// C-x C-+, C-x C--, C-x C-0 (text-scale-adjust's keys; `step` 1, -1 or 0) and, right after one of them, `+`, `=`,
/// `-` or `0` alone again: the text a step of 1.2 larger or smaller (Emacs's text-scale-mode-step), or back to the
/// default, every buffer at once, grimacs.ini keeping it.
pub(crate) fn text_scale(a: &mut App, step: i32) {
    let pct = text_scale_step(a, step);
    st(a).scale_more = true;
    // TRANSLATORS: Grimacs's echo area after C-x C-+, C-x C-- or C-x C-0 (text-scale-adjust): %d the text's size in
    // percent (keep %d%%); +, - and 0 are keys (keep them). One line of about 1300 px at 44 px.
    echo(a, &cformat!(tr("Text size %d%%. Use +,-,0 for further adjustment"), pct as i32));
}

/// Ctrl or Command with + (or =) and - (`step` 1 or -1): the same step as C-x C-+ and C-x C--, with no keys after it, so
/// a `-` typed next is a dash.
fn text_zoom(a: &mut App, step: i32) {
    let pct = text_scale_step(a, step);
    // TRANSLATORS: Grimacs's echo area after Ctrl or Command with + or - (the text size on the fly): %d the text's size
    // in percent (keep %d%%). About 500 px at 44 px.
    echo(a, &cformat!(tr("Text size %d%%"), pct as i32));
}

/// The text a step of 1.2 larger (`step` above 0) or smaller (below 0), or back to the default (0), every buffer at
/// once, grimacs.ini keeping it. Returns the size now, in percent.
fn text_scale_step(a: &mut App, step: i32) -> u16 {
    let now = text_scale_pct(&st(a).ini) as f32;
    let want = match step {
        0 => TEXT_SCALE_DEFAULT as f32,
        s if s > 0 => now * 1.2,
        _ => now / 1.2,
    };
    let pct = (want.round() as u16).clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX);
    st(a).ini.zoom = if pct == TEXT_SCALE_DEFAULT { 0 } else { pct };
    ini_save(a);
    g::redraw(a);
    pct
}

// ---- org-pretty ----

/// M-x org-pretty: org-pretty off or on in every buffer (kept in grimacs.ini as `pretty=0` while off), the screen
/// drawn again.
fn org_pretty(a: &mut App) {
    let s = st(a);
    let on = s.plain;
    s.ini.plain = !on;
    ini_save(a);
    pretty_set(a, on);
    // TRANSLATORS: Grimacs's echo area after M-x org-pretty (Emacs's words for a mode turned on): the notes are
    // drawn with their markup out of sight. One line of about 700 px at 44 px.
    let on_msg = tr("Org-pretty mode enabled");
    // TRANSLATORS: Grimacs's echo area after M-x org-pretty again: the notes' markup shown as it is. One line of
    // about 700 px at 44 px.
    let off_msg = tr("Org-pretty mode disabled");
    let again = crate::grimacsrun::sets_again(a, "org-pretty");
    echo(a, &format!("{}{again}", if on { on_msg } else { off_msg }));
}

/// M-x org-indent-mode (#560): org-indent off or on in the current buffer, the screen drawn again. Called by the init
/// file's code (a hook's `#'org-indent-mode`) it turns it on, as Emacs's minor modes do when Lisp calls them, quietly.
fn org_indent(a: &mut App) {
    let lisp = crate::grimacsrun::from_lisp(a);
    let i = st(a).cur;
    let on = lisp || !g::indent_of(st(a), i);
    indent_set(a, Some(on));
    if lisp {
        return;
    }
    let msg = if cur(a).doc.dialect != Dialect::Org {
        // TRANSLATORS: Grimacs's echo area after M-x org-indent-mode in a buffer that is not an Org file (a Markdown
        // note, *scratch*): it indents Org headings only. One line of about 900 px at 44 px.
        tr("Org-Indent mode indents Org buffers only")
    } else if on {
        // TRANSLATORS: Grimacs's echo area after M-x org-indent-mode (Emacs's words for a buffer's mode turned on):
        // headings and their text indented by level. One line of about 900 px at 44 px.
        tr("Org-Indent mode enabled in current buffer")
    } else {
        // TRANSLATORS: Grimacs's echo area after M-x org-indent-mode again: every line from the left edge. One line
        // of about 900 px at 44 px.
        tr("Org-Indent mode disabled in current buffer")
    };
    echo(a, msg);
}

/// M-x grimacs-on-screen-keyboard (#563): Settings' On-screen keyboard in Grimacs off or on (the header's keyboard
/// button, and a tapped or clicked question's on-screen keyboard), saved with the settings; the screen drawn again.
fn osk_toggle(a: &mut App) {
    let on = !a.settings.grimacs_keyboard;
    a.settings.grimacs_keyboard = on;
    settings_save(&a.settings);
    // TRANSLATORS: Grimacs's echo area after M-x grimacs-on-screen-keyboard: its header's keyboard button is shown and
    // questions open the on-screen keyboard (Settings > Controls, On-screen keyboard in Grimacs). About 900 px at 44 px.
    let on_msg = tr("On-screen keyboard enabled");
    // TRANSLATORS: Grimacs's echo area after M-x grimacs-on-screen-keyboard again: no keyboard button, and questions
    // stay in the echo row. About 900 px at 44 px.
    let off_msg = tr("On-screen keyboard disabled");
    echo(a, if on { on_msg } else { off_msg });
    g::redraw(a);
}

/// org-indent in the current buffer set (`Some`), or toggled (`None`: the init file's `(org-indent-mode 'toggle)`),
/// the screen drawn again.
pub(crate) fn indent_set(a: &mut App, on: Option<bool>) {
    let i = st(a).cur;
    let now = g::indent_of(st(a), i);
    let on = on.unwrap_or(!now);
    let b = &mut st(a).bufs[i];
    b.indent = Some(on);
    b.doc.indent = on;
    if on != now {
        g::redraw(a);
    }
}

/// Org's display set for the session (M-x org-pretty, or the init file's `(org-pretty -1)`): every buffer's, drawn
/// again when it changed.
pub(crate) fn pretty_set(a: &mut App, on: bool) {
    let s = st(a);
    if s.plain != on {
        return;
    }
    s.plain = !on;
    for b in &mut s.bufs {
        b.doc.pretty = on;
    }
    g::redraw(a);
}

// ---- the minibuffer's questions ----

/// The minibuffer opened for a question (the on-screen keyboard's when the last input was a tap).
pub(crate) fn open_mini(a: &mut App, ask: Ask, prompt: &str, initial: &str, cands: Vec<Cand>, create: bool) {
    let s = st(a);
    s.prefix.clear();
    s.prefix_at = 0;
    s.wk = None;
    s.describe = false;
    s.ask = ask;
    s.echo.clear();
    let touch = s.touch;
    mini_open(&mut s.mini, prompt, initial, cands, create, touch);
    g::redraw_over(a, false);
}

/// A y-or-n question.
fn open_yn(a: &mut App, ask: Ask, prompt: &str) {
    open_mini(a, ask, "", "", Vec::new(), false);
    let s = st(a);
    let touch = s.touch;
    mini_open_yn(&mut s.mini, prompt, touch);
    g::redraw_over(a, false);
}

/// The minibuffer closed with `e`: the question's answer acted on (or C-g's Quit).
pub(crate) fn mini_finish(a: &mut App, e: MiniEnd) {
    if e == MiniEnd::None {
        return;
    }
    let s = st(a);
    let ask = std::mem::take(&mut s.ask);
    s.mini.open = false;
    keyboard_close(&mut s.mini.kb);
    let r0 = s.redraws;
    let quit = e == MiniEnd::Quit;
    if quit {
        quit_ask(a, ask);
    } else {
        answer(a, ask, e);
    }
    // (steps of the init file's commands waiting for this answer go on; C-g drops them)
    crate::grimacsrun::after_mini(a, quit);
    if st(a).redraws == r0 {
        g::redraw_over(a, false);
    }
}

/// The input changed: isearch finds again.
pub(crate) fn mini_changed(a: &mut App) {
    match st(a).ask {
        Ask::Isearch(back, start) | Ask::EvilSearch(back, start) => {
            let q = st(a).mini.input.text().to_string();
            isearch_at(a, &q, start, back);
        }
        Ask::Ex => crate::grimacsevil::evil_ex_cands(a),
        // (one key picks: the on-screen keyboard's first character typed is that key)
        Ask::Cap(_) => crate::grimacscapture::mini_changed(a),
        Ask::OpenLinks(..) => {
            let c = st(a).mini.input.text().chars().next();
            if let Some(c) = c {
                mini_finish(a, MiniEnd::Input(c.to_string()));
            }
        }
        _ => {}
    }
}

/// C-g on a question.
fn quit_ask(a: &mut App, ask: Ask) {
    match ask {
        Ask::Isearch(_, start) | Ask::EvilSearch(_, start) => {
            cur(a).doc.buf.set_caret(start, false);
        }
        Ask::Conflict(name, _) => {
            if let Some(i) = g::buf_index(a, &name) {
                st(a).bufs[i].asked = true;
            }
            st(a).kill_skip.clear();
        }
        Ask::SaveKill(_) | Ask::KillAnyway => st(a).kill_skip.clear(),
        Ask::MakeDirs(..) | Ask::Backup(..) => {
            canceled(a);
            return;
        }
        Ask::SaveSome(_) => {
            st(a).kill_skip.clear();
            st(a).saved_some = 0;
        }
        Ask::Cap(q) => {
            if crate::grimacscapture::quit(a, &q) {
                return;
            }
        }
        _ => {}
    }
    // TRANSLATORS: Grimacs's echo area after C-g (Emacs's keyboard-quit). One word, about 300 px at 44 px.
    echo(a, tr("Quit"));
}

/// The text an answer carries.
fn answer_text(e: &MiniEnd) -> String {
    match e {
        MiniEnd::Pick(_, t) | MiniEnd::Create(t) | MiniEnd::Input(t) => t.clone(),
        _ => String::new(),
    }
}

fn answer(a: &mut App, ask: Ask, e: MiniEnd) {
    let mut text = answer_text(&e);
    let pick = if let MiniEnd::Pick(i, _) = e { Some(i) } else { None };
    let yes = pick == Some(1);
    // (a yes-or-no asked as a y-or-n, use-short-answers: its answer read as the long one)
    if st(a).mini.short {
        text = if yes { "yes" } else { "no" }.to_string();
    }
    match ask {
        Ask::None => {}
        Ask::Mx => match pick.and_then(|i| COMMANDS.get(i)).map(|c| c.1).or_else(|| cmd_by_name(text.trim())) {
            Some(c) => run(a, c),
            None => match st(a).config.cmd(text.trim()) {
                Some(i) => crate::grimacsrun::run_top(a, crate::grimacsinit::Step::User(i)),
                // TRANSLATORS: (also) when a search finds nothing.
                None => echo(a, tr("No matches")),
            },
        },
        Ask::FindFile => find_file_answer(a, &text),
        Ask::SwitchBuffer => {
            let name = if text.trim().is_empty() { switch_default(a) } else { text };
            if let Some(i) = g::buf_index(a, &name) {
                show(a, i);
            }
        }
        Ask::KillBuffer => {
            let name = if text.trim().is_empty() { cur(a).name.clone() } else { text };
            if let Some(i) = g::buf_index(a, &name) {
                kill_buffer(a, i);
            }
        }
        Ask::NodeFind(md) => node_find_answer(a, &e, md),
        Ask::NodeInsert(s0, s1) => node_insert_answer(a, &e, s0, s1),
        Ask::Edit(q) => crate::grimacsedit::answer(a, q, &text),
        Ask::Date(q) => crate::grimacsagenda::answer(a, q, &text),
        Ask::Table => crate::grimacstable::answer(a, &text),
        Ask::Refile(copy) => crate::grimacsrefile::answer(a, copy, pick, &text),
        Ask::Roam(q) => crate::grimacsroamedit::answer(a, q, &e),
        Ask::BookmarkSet => bookmark_set(a, text.trim()),
        Ask::BookmarkJump => {
            let bm = st(a).ini.bookmarks.iter().find(|b| b.2 == text).cloned();
            if let Some((off, rel, _)) = bm {
                visit_entry(a, &rel, Place::At(off));
            }
        }
        Ask::Recent => {
            if let Some((nb, pid)) = nav_external_target(&text).map(|(n, p)| (n.to_string(), p)) {
                open_page(a, &nb, pid);
            } else if let Some(r) = pick.and_then(|i| st(a).picks.get(i).cloned()) {
                if let Some((nb, pid)) = nav_external_target(&r).map(|(n, p)| (n.to_string(), p)) {
                    open_page(a, &nb, pid);
                } else {
                    visit_entry(a, &r, Place::Keep);
                }
            }
        }
        Ask::Project => {
            if let Some(nb) = pick.and_then(|i| st(a).picks.get(i).cloned()) {
                open_page(a, &nb, 0);
            }
        }
        Ask::Value(key, add) => value_answer(a, key, add, text.trim()),
        Ask::Song => {
            let song = text.trim().to_string();
            // TRANSLATORS: Grimacs's chord chart, its second question: the song's artist. About 600 px at 44 px.
            open_mini(a, Ask::Artist(song), tr("Artist: "), "", Vec::new(), false);
        }
        Ask::Artist(song) => {
            let artist = text.trim().to_string();
            let last = st(a).ini.transcriber.clone();
            // TRANSLATORS: Grimacs's chord chart, its third question: who wrote the chart down (the last answer
            // offered). About 600 px at 44 px.
            open_mini(a, Ask::Transcriber(song, artist), tr("Transcriber: "), &last, Vec::new(), false);
        }
        Ask::Transcriber(song, artist) => {
            let tx = text.trim().to_string();
            if line_ok(&tx) {
                st(a).ini.transcriber = tx.clone();
            }
            let title = format!("{artist} - {song}");
            let fields = vec![("song".to_string(), song), ("artist".to_string(), artist), ("transcriber".to_string(), tx)];
            capture(a, NewNode { title, template: Template::ChordChart, fields, page: None }, None);
        }
        Ask::Link(range) => {
            let t = text.trim().to_string();
            if !t.is_empty() {
                // TRANSLATORS: Grimacs's C-c C-l (org-insert-link), its second question: the text the link shows.
                // About 600 px at 44 px.
                open_mini(a, Ask::LinkDesc(t, range), tr("Description: "), "", Vec::new(), false);
            }
        }
        Ask::LinkDesc(target, range) => insert_link(a, &target, text.trim(), range),
        Ask::CaptureNote(nb, pid, desc) => {
            let title = text.trim().to_string();
            if !title.is_empty() {
                capture(a, NewNode { title, template: Template::FromPage, fields: Vec::new(), page: Some((nb, pid, desc)) }, None);
            }
        }
        Ask::Conflict(name, then) => {
            let Some(i) = g::buf_index(a, &name) else { return };
            if yes && matches!(st(a).bufs[i].loc, Loc::File { .. }) {
                // (the file as it is now taken as the one the edits go over; the save's other steps go on)
                if let Loc::File { real, .. } = &st(a).bufs[i].loc {
                    let now = gfile::stamp(real);
                    let b = &mut st(a).bufs[i];
                    b.stamp = now;
                    b.conflict = false;
                }
                file_saved_then(a, i, then);
                return;
            }
            if yes {
                if !write_buffer(a, i) {
                    echo(a, tr("Not saved"));
                    return;
                }
                g::sync_mode_now(a);
            } else {
                let Some(auto) = write_autosave(a, i) else {
                    echo(a, tr("Not saved"));
                    st(a).bufs[i].asked = true;
                    return;
                };
                revert(a, i);
                // TRANSLATORS: Grimacs's echo area after answering n to the changed-file question: the note was read
                // again and the edits kept in its auto-save file, %s (#name#). One line of about 1200 px at 44 px.
                echo(a, &cformat!(tr("Your edits are in %s"), auto.as_str()));
            }
            go_on(a, then);
        }
        Ask::MakeDirs(name, then) => make_dirs_answer(a, &name, then, yes),
        Ask::Backup(name, then) => {
            let Some(i) = g::buf_index(a, &name) else { return };
            if !yes {
                canceled(a);
                return;
            }
            // (saved without a backup this run, as Emacs does after the same answer)
            st(a).bufs[i].backed_up = true;
            file_saved_then(a, i, then);
        }
        Ask::SaveSome(name) => {
            if let Some(i) = g::buf_index(a, &name) {
                if yes {
                    match save_asking(a, i, Then::SaveAll) {
                        None => return,
                        Some(true) => {
                            st(a).saved_some += 1;
                            g::sync_mode_now(a);
                        }
                        Some(false) => st(a).kill_skip.push(name),
                    }
                } else {
                    st(a).kill_skip.push(name);
                }
            }
            go_on(a, Then::SaveAll);
        }
        Ask::MakeDirectory => make_directory_answer(a, &text),
        Ask::Eval => crate::grimacsrun::eval_answer(a, &text),
        Ask::DescribeVar => crate::grimacsrun::describe_variable_answer(a, &text),
        Ask::OpenLinks(links, from) => open_links_answer(a, links, from, e),
        Ask::Cap(q) => crate::grimacscapture::answer(a, q, e),
        Ask::QuitAnyway => match text.trim() {
            "yes" => a.running = false,
            "no" => {}
            _ => ask_quit_anyway(a),
        },
        Ask::KillModified(name) => {
            if let Some(i) = g::buf_index(a, &name) {
                match text.trim() {
                    "yes" => kill_now(a, i),
                    "no" => {}
                    _ => kill_buffer(a, i),
                }
            }
        }
        Ask::SaveKill(name) => {
            if let Some(i) = g::buf_index(a, &name).filter(|_| yes) {
                match save_asking(a, i, Then::Kill) {
                    // (the changed file's question is up: its answer goes on)
                    None => return,
                    Some(true) => g::sync_mode_now(a),
                    Some(false) => {
                        // (a computer file's failure has said why)
                        if !matches!(st(a).bufs[i].loc, Loc::File { .. }) {
                            echo(a, tr("Not saved"));
                        }
                        st(a).kill_skip.push(name);
                    }
                }
            } else {
                st(a).kill_skip.push(name);
            }
            kill_next(a);
        }
        Ask::KillAnyway => kill_anyway(a, &text),
        Ask::CreateTitle(title) => {
            if yes {
                capture(a, NewNode { title, ..Default::default() }, None);
            }
        }
        Ask::Butterfly => {
            if yes {
                // TRANSLATORS: Grimacs's M-x butterfly, shown just before the screen flashes (a joke on Emacs's).
                // One line of about 900 px at 44 px.
                echo(a, tr("Amazing physics going on…"));
                st(a).butterfly_at = now_ms().wrapping_add(1500) | 1;
            }
        }
        Ask::Isearch(_, _) => {
            // (RET: the match stays selected, the caret at its end)
            st(a).mark = false;
        }
        Ask::Ex => crate::grimacsevil::evil_ex(a, &text),
        Ask::EvilSearch(back, start) => crate::grimacsevil::evil_search(a, &text, back, start),
        Ask::Dread(q) => crate::dread::dread_answer(a, q, &text),
    }
}

// ---- commands ----

/// A command run on the buffer in front.
pub(crate) fn run(a: &mut App, c: Cmd) {
    let kind = cur(a).kind;
    let t = now_ms();
    if kind == Kind::Dashboard {
        match c {
            Cmd::LineNext | Cmd::CharFwd => return g::dash_move(a, 1),
            Cmd::LinePrev | Cmd::CharBack => return g::dash_move(a, -1),
            _ => {}
        }
    }
    let key = |k: EditKey| k;
    if crate::grimacstable::run(a, c) || crate::grimacsrefile::run(a, c) || crate::grimacsroamedit::run(a, c) || crate::grimacsexport::run(a, c) || crate::grimacsedit::run(a, c) || crate::grimacsorg::run(a, c) || crate::grimacsagenda::run(a, c) || crate::grimacscapf::run(a, c) || crate::grimacscapture::run(a, c) {
        return;
    }
    match c {
        Cmd::Quit => quit(a),
        Cmd::Mx => {
            let mut cands: Vec<Cand> = COMMANDS.iter().enumerate().map(|(i, (n, _))| Cand { text: n.to_string(), note: String::new(), arg: i }).collect();
            // (the init file's commands, their docstrings as the notes)
            for (k, (n, doc)) in st(a).config.mx().into_iter().enumerate() {
                if cmd_by_name(&n).is_none() {
                    cands.push(Cand { text: n, note: doc, arg: COMMANDS.len() + k });
                }
            }
            cands.sort_by(|x, y| x.text.cmp(&y.text));
            open_mini(a, Ask::Mx, "M-x ", "", cands, false);
        }
        Cmd::FindFile => {
            // (on a reader, the init file's default-directory, a folder in Notes, when the buffer in front has none)
            let b = cur(a);
            let in_note = matches!((&b.loc, b.kind), (Loc::Note(_), Kind::File));
            let dir = if in_note { String::new() } else { reader_default_dir(a) };
            find_file(a, &dir)
        }
        Cmd::Save => save_cmd(a),
        Cmd::SaveSome => {
            st(a).kill_skip.clear();
            st(a).saved_some = 0;
            save_all_asking(a, Then::SaveAll);
        }
        Cmd::SwitchBuffer => {
            let def = switch_default(a);
            let mut order: Vec<usize> = (0..st(a).bufs.len()).filter(|&i| i != st(a).cur).collect();
            order.sort_by_key(|&i| std::cmp::Reverse(st(a).bufs[i].shown));
            let cands = order.iter().map(|&i| Cand { text: st(a).bufs[i].name.clone(), note: String::new(), arg: i }).collect();
            // TRANSLATORS: Grimacs's C-x b prompt (switch-to-buffer): %s the buffer RET shows. About 1100 px at 44 px.
            let p = cformat!(tr("Switch to buffer (default %s): "), def.as_str());
            open_mini(a, Ask::SwitchBuffer, &p, "", cands, false);
        }
        Cmd::KillBuffer => {
            let def = cur(a).name.clone();
            // (the default first, as RET with nothing typed takes the first row)
            let c = st(a).cur;
            let order = std::iter::once(c).chain((0..st(a).bufs.len()).filter(|&i| i != c));
            let cands = order.map(|i| Cand { text: st(a).bufs[i].name.clone(), note: String::new(), arg: i }).collect();
            // TRANSLATORS: Grimacs's C-x k prompt (kill-buffer): %s the buffer RET closes. About 1100 px at 44 px.
            let p = cformat!(tr("Kill buffer (default %s): "), def.as_str());
            open_mini(a, Ask::KillBuffer, &p, "", cands, false);
        }
        Cmd::SaveKill => save_buffers_kill(a),
        Cmd::OrgPretty => org_pretty(a),
        Cmd::OrgIndentMode => org_indent(a),
        Cmd::OnScreenKeyboard => osk_toggle(a),
        Cmd::Dread => crate::dread::dread_ask(a),
        Cmd::MakeDirectory => make_directory(a),
        Cmd::Undo => {
            g::edit(a, key(EditKey::Undo), t);
        }
        Cmd::Redo => {
            g::edit(a, key(EditKey::Redo), t);
        }
        Cmd::MarkWhole => {
            let b = &mut cur(a).doc.buf;
            let n = b.len();
            b.set_caret(n, false);
            b.set_caret(0, true);
            st(a).mark = true;
            g::after(a, Did::Moved);
        }
        Cmd::ExchangeMark => {
            let b = &mut cur(a).doc.buf;
            let s = b.sel();
            b.set_sel(crate::textedit::Sel { caret: s.anchor, anchor: s.caret, at_end: false });
            st(a).mark = s.anchor != s.caret;
            g::after(a, Did::Moved);
        }
        Cmd::SetMark => {
            let b = &mut cur(a).doc.buf;
            let c = b.caret();
            let had = b.has_selection();
            b.set_caret(c, false);
            st(a).mark = true;
            if had {
                g::after(a, Did::Moved);
            }
            // TRANSLATORS: Grimacs's echo area after C-SPC (Emacs's words): moves now select. About 400 px at 44 px.
            echo(a, tr("Mark set"));
        }
        Cmd::BookmarkSet => {
            if kind != Kind::File {
                return;
            }
            let title = buffer_title(a);
            let cands = bookmark_cands(a);
            // TRANSLATORS: Grimacs's C-x r m prompt (bookmark-set): the bookmark's name. About 600 px at 44 px.
            open_mini(a, Ask::BookmarkSet, tr("Bookmark: "), &title, cands, true);
        }
        Cmd::BookmarkJump => {
            let cands = bookmark_cands(a);
            if cands.is_empty() {
                // TRANSLATORS: Grimacs's echo area when C-x r b finds no bookmark. About 600 px at 44 px.
                echo(a, tr("No bookmarks yet."));
                return;
            }
            // TRANSLATORS: Grimacs's C-x r b prompt (bookmark-jump). About 700 px at 44 px.
            open_mini(a, Ask::BookmarkJump, tr("Jump to bookmark: "), "", cands, false);
        }
        Cmd::BookmarkList => bookmark_list(a),
        Cmd::Project => project(a),
        Cmd::OneWindow => {
            // TRANSLATORS: Grimacs's echo area for the window keys (C-x 1, 2, 3, 0, o): Grimacs has one window, and
            // a joke on e-paper. One line of about 900 px at 44 px.
            echo(a, tr("One window: this is paper."));
        }
        Cmd::DescribeKey => {
            st(a).describe = true;
            st(a).prefix.clear();
            st(a).echo = "C-h k-".into();
        }
        Cmd::Messages => messages(a),
        Cmd::Guide => crate::grimacsguide::guide(a),
        Cmd::Dashboard => show(a, 0),
        Cmd::NodeFind | Cmd::Capture => node_find(a, false),
        Cmd::CaptureMarkdown => node_find(a, true),
        Cmd::NodeInsert => node_insert(a),
        Cmd::TextScaleUp => text_scale(a, 1),
        Cmd::TextScaleDown => text_scale(a, -1),
        Cmd::TextScaleSet => text_scale(a, 0),
        Cmd::ZoomIn => text_zoom(a, 1),
        Cmd::ZoomOut => text_zoom(a, -1),
        // (grimacsedit.rs's, run above)
        Cmd::QueryReplace | Cmd::ReplaceString | Cmd::FillParagraph | Cmd::TransposeChars | Cmd::TransposeWords | Cmd::UpcaseWord | Cmd::DowncaseWord
        | Cmd::CapitalizeWord | Cmd::Occur | Cmd::KmacroStart | Cmd::KmacroEnd | Cmd::KmacroEndAndCall | Cmd::KmacroStartOrCounter | Cmd::KmacroEndOrCall
        | Cmd::CopyToRegister | Cmd::InsertRegister | Cmd::PointToRegister | Cmd::JumpToRegister | Cmd::KillRectangle | Cmd::YankRectangle
        | Cmd::OpenRectangle | Cmd::StringRectangle => {}
        // (grimacsorg.rs's, run above)
        Cmd::OrgCycle | Cmd::GlobalCycle | Cmd::ShowAll | Cmd::MetaUp | Cmd::MetaDown | Cmd::PromoteSubtree | Cmd::DemoteSubtree | Cmd::PriorityUp
        | Cmd::PriorityDown | Cmd::TodoPrev | Cmd::TodoNext | Cmd::UpdateCookies | Cmd::NarrowSubtree | Cmd::NarrowRegion | Cmd::Widen => {}
        // (grimacsagenda.rs's, run above)
        Cmd::Agenda | Cmd::AgendaWeek | Cmd::TodoList | Cmd::TimeStamp | Cmd::TimeStampInactive | Cmd::Schedule | Cmd::Deadline => {}
        // (grimacscapf.rs's, run above)
        Cmd::CompletionAtPoint => {}
        // (grimacstable.rs's, run above)
        Cmd::TableCreate | Cmd::TableAlign | Cmd::CtrlCMinus | Cmd::ShiftMetaUp | Cmd::ShiftMetaDown => {}
        Cmd::Refile | Cmd::RefileCopy | Cmd::ArchiveSubtree | Cmd::ArchiveTag | Cmd::ArchiveSibling => {}
        Cmd::Export | Cmd::ExportMdFile | Cmd::ExportMdBuffer | Cmd::ExportHtmlFile | Cmd::ExportHtmlBuffer | Cmd::ExportTextFile | Cmd::ExportTextBuffer => {}
        Cmd::RoamExtractSubtree | Cmd::RoamRefile | Cmd::RoamRefFind | Cmd::RoamPromoteBuffer | Cmd::RoamDemoteBuffer => {}
        Cmd::RoamBuffer => crate::grimacsroambuf::toggle(a),
        Cmd::Graph => graph(a),
        Cmd::ChordChart => chord_chart(a),
        // (the dailies' commands are grimacscapture.rs's)
        Cmd::DailyToday | Cmd::DailyYesterday | Cmd::DailyTomorrow | Cmd::DailyCapture | Cmd::DailyCaptureYesterday | Cmd::DailyCaptureTomorrow | Cmd::DailyGotoDate | Cmd::DailyCaptureDate | Cmd::DailyNext | Cmd::DailyPrev | Cmd::DailyFindDirectory => {}
        Cmd::Recenter => {
            // (C-l: the screen drawn again and cleaned, the one flash a user asks for)
            g::draw_all(a);
            app_invalidate_all(a, RefreshMode::Clean);
        }
        Cmd::SearchFwd | Cmd::SearchBack => {
            if kind == Kind::Dashboard {
                return;
            }
            let back = c == Cmd::SearchBack;
            let start = cur(a).doc.buf.caret();
            open_mini(a, Ask::Isearch(back, start), if back { "I-search backward: " } else { "I-search: " }, "", Vec::new(), false);
        }
        Cmd::ScrollUp | Cmd::ScrollDown => {
            if textview_page(&mut cur(a).doc, c == Cmd::ScrollUp, true) {
                g::after(a, Did::Moved);
            }
        }
        Cmd::BufStart => {
            g::edit(a, EditKey::DocStart(false), t);
        }
        Cmd::BufEnd => {
            g::edit(a, EditKey::DocEnd(false), t);
        }
        Cmd::CharFwd => {
            g::edit(a, EditKey::Kb(KbInput::Right(false)), t);
        }
        Cmd::CharBack => {
            g::edit(a, EditKey::Kb(KbInput::Left(false)), t);
        }
        Cmd::LineNext => {
            g::edit(a, EditKey::Down(false), t);
        }
        Cmd::LinePrev => {
            g::edit(a, EditKey::Up(false), t);
        }
        Cmd::LineStart => {
            g::edit(a, EditKey::Kb(KbInput::Home(false)), t);
        }
        Cmd::LineEnd => {
            g::edit(a, EditKey::Kb(KbInput::End(false)), t);
        }
        Cmd::WordFwd => {
            g::edit(a, EditKey::WordRight(false), t);
        }
        Cmd::WordBack => {
            g::edit(a, EditKey::WordLeft(false), t);
        }
        Cmd::DeleteChar => {
            g::edit(a, EditKey::Delete, t);
        }
        Cmd::KillWord | Cmd::KillWordBack | Cmd::KillLine | Cmd::KillRegion | Cmd::CopyRegion => kill_cmd(a, c),
        Cmd::Yank => {
            interprogram_paste(a);
            let clip = keyboard_clipboard();
            if clip.is_empty() || !g::may_edit(a) {
                return;
            }
            let (s0, s1) = cur(a).doc.buf.selection();
            if textdoc_replace(&mut cur(a).doc, s0, s1, &clip, t) {
                g::after(a, Did::Edited);
            }
        }
        Cmd::OpenAtPoint => open_at_point(a),
        Cmd::InsertLink => {
            if kind != Kind::File && kind != Kind::Scratch {
                return;
            }
            let range = link_here(a).map(|l| (l.start, l.end));
            // TRANSLATORS: Grimacs's C-c C-l prompt (org-insert-link): the link's target (id:..., file:..., a web
            // address). About 500 px at 44 px.
            open_mini(a, Ask::Link(range), tr("Link: "), "", Vec::new(), false);
        }
        Cmd::MarkRingGoto => mark_ring_goto(a),
        Cmd::Todo => {
            let (text, d, at) = here(a);
            let e = roam_todo_cycle(&text, d, at);
            apply_edits(a, &e, None);
            // (a parent's [n/m] cookie counted again)
            crate::grimacsorg::cookies(a);
        }
        Cmd::CtrlCCtrlC => {
            if cur(a).capture.is_some() {
                let i = st(a).cur;
                if save_asking(a, i, Then::Finish) == Some(true) {
                    finish_capture(a);
                } else if !st(a).mini.open {
                    echo(a, tr("Not saved"));
                }
                return;
            }
            let (text, _, at) = here(a);
            let ps = text[..at].rfind('\n').map_or(0, |k| k + 1);
            if g::may_edit(a) && textdoc_toggle_box(&mut cur(a).doc, ps, t) {
                g::after(a, Did::Edited);
            }
            // (the statistics cookies counted again: a box toggled, or C-c C-c on a cookie)
            crate::grimacsorg::cookies(a);
        }
        Cmd::CaptureKill => capture_kill(a),
        Cmd::SetTags | Cmd::TagAdd => value_ask(a, RoamKey::Tag, true),
        Cmd::TagRemove => value_ask(a, RoamKey::Tag, false),
        Cmd::AliasAdd => value_ask(a, RoamKey::Alias, true),
        Cmd::AliasRemove => value_ask(a, RoamKey::Alias, false),
        Cmd::RefAdd => value_ask(a, RoamKey::Ref, true),
        Cmd::RefRemove => value_ask(a, RoamKey::Ref, false),
        Cmd::MetaReturn => {
            let (text, d, at) = here(a);
            let blank = st(a).config.vars.new_entry_blank;
            let (e, caret) = if d == Dialect::Org { crate::orgline::org_meta_return(&text, at, blank) } else { (Vec::new(), at) };
            if e.is_empty() {
                g::edit(a, EditKey::Kb(KbInput::Done), t);
            } else {
                apply_edits(a, &e, Some(caret));
            }
        }
        Cmd::MetaLeft | Cmd::MetaRight => {
            let out = c == Cmd::MetaLeft;
            let (text, d, at) = here(a);
            let e = if d == Dialect::Org { crate::orgline::org_shift_level(&text, at, out) } else { Vec::new() };
            if e.is_empty() {
                g::edit(a, if out { EditKey::WordLeft(false) } else { EditKey::WordRight(false) }, t);
            } else {
                apply_edits(a, &e, None);
            }
        }
        Cmd::Eval => crate::grimacsrun::eval_last_sexp(a),
        Cmd::EvalBuffer => crate::grimacsrun::eval_buffer(a),
        Cmd::EvalExpression => crate::grimacsrun::eval_expression(a),
        Cmd::FindInit => crate::grimacsrun::find_init(a),
        Cmd::DescribeVariable => crate::grimacsrun::describe_variable(a),
        Cmd::IdGetCreate => {
            let (text, d, at) = here(a);
            let (e, id) = roam_ensure_id(&text, d, at);
            apply_edits(a, &e, None);
            if !id.is_empty() {
                echo(a, &id);
            }
        }
        Cmd::NodeRandom => {
            let c = roam_candidates("", false);
            let ids: Vec<String> = c.into_iter().filter_map(|c| if let CandidateKind::Node { id, .. } = c.kind { Some(id) } else { None }).collect();
            if !ids.is_empty() {
                let k = (now_ms() as usize ^ sys_wall_clock() as usize) % ids.len();
                open_node(a, &ids[k]);
            }
        }
        Cmd::DbSync => {
            roam_sync_now(2000);
            index_notice(a);
        }
        Cmd::Recentf => recentf(a),
        Cmd::Revert => {
            if kind == Kind::File {
                let i = st(a).cur;
                if revert(a, i) {
                    echo(a, tr("Reverted buffer from file"));
                }
            }
        }
        Cmd::Recover => recover(a),
        Cmd::EvilMode => crate::grimacsevil::evil_toggle(a),
        Cmd::Butterfly => {
            // TRANSLATORS: Grimacs's M-x butterfly (a joke on Emacs's): a y-or-n question; keep "(y or n)" as it is.
            // One line of about 1700 px at 44 px.
            open_yn(a, Ask::Butterfly, tr("Do you really want to unleash the powers of the butterfly? (y or n)"));
        }
    }
}

/// C-g: what is pending let go (a prefix, which-key, the mark, describe-key), "Quit".
fn quit(a: &mut App) {
    crate::grimacsevil::evil_quit(a);
    let s = st(a);
    s.describe = false;
    let had_wk = s.wk.is_some();
    s.prefix.clear();
    s.prefix_at = 0;
    s.wk = None;
    let mark = std::mem::take(&mut s.mark);
    if had_wk {
        g::redraw_over(a, false);
    }
    if mark || cur(a).doc.buf.has_selection() {
        let b = &mut cur(a).doc.buf;
        let c = b.caret();
        b.set_caret(c, false);
        g::after(a, Did::Moved);
    }
    echo(a, tr("Quit"));
}

/// The text, dialect and caret of the buffer in front.
fn here(a: &mut App) -> (String, Dialect, usize) {
    let d = &cur(a).doc;
    (d.buf.text().to_string(), d.dialect, d.buf.caret())
}

/// Edits (end to start) put in as one undo step, the caret then at `caret` when given.
pub(crate) fn apply_edits(a: &mut App, e: &[TextEdit], caret: Option<usize>) {
    if e.is_empty() || !g::may_edit(a) {
        return;
    }
    if textdoc_edits(&mut cur(a).doc, e, now_ms()) {
        if let Some(c) = caret {
            cur(a).doc.buf.set_caret(c, false);
        }
        g::after(a, Did::Edited);
    }
}

/// What a kill puts on the kill slot (the keyboard's clipboard) put on the system's clipboard too (Emacs's
/// select-enable-clipboard), and kept as what Grimacs put there last.
pub(crate) fn interprogram_cut(a: &mut App, text: &str) {
    keyboard_clipboard_set(text);
    light::sys_clipboard_set(text);
    st(a).clip_last = text.to_string();
}

/// Before a yank (Emacs's interprogram-paste): the system's clipboard, when another program put text there since
/// Grimacs last did, goes on the kill slot first.
pub(crate) fn interprogram_paste(a: &mut App) {
    if let Some(t) = light::sys_clipboard_text() {
        if !t.is_empty() && t != st(a).clip_last {
            keyboard_clipboard_set(&t);
            st(a).clip_last = t;
        }
    }
}

/// The kill commands: C-w and M-w the region, C-k to the line's end (its line break when at the end), M-d and
/// M-DEL a word; what goes is put on the one kill slot, the keyboard's clipboard, and the system's.
fn kill_cmd(a: &mut App, c: Cmd) {
    let (text, _, at) = here(a);
    let (s0, s1) = cur(a).doc.buf.selection();
    let (from, to) = match c {
        Cmd::KillRegion | Cmd::CopyRegion => (s0, s1),
        Cmd::KillWord => (at, word_right(&text, at)),
        Cmd::KillWordBack => (word_left(&text, at), at),
        _ => {
            let e = text[at..].find('\n').map_or(text.len(), |k| at + k);
            (at, if e == at && at < text.len() { at + 1 } else { e })
        }
    };
    if from >= to {
        return;
    }
    interprogram_cut(a, &text[from..to]);
    if c == Cmd::CopyRegion {
        st(a).mark = false;
        let b = &mut cur(a).doc.buf;
        let k = b.caret();
        b.set_caret(k, false);
        g::after(a, Did::Moved);
        return;
    }
    if g::may_edit(a) && textdoc_replace(&mut cur(a).doc, from, to, "", now_ms()) {
        g::after(a, Did::Edited);
    }
}

/// C-x C-s: the buffer in front written ("Wrote %s"), its file looked at first.
fn save_cmd(a: &mut App) {
    let i = st(a).cur;
    let b = &st(a).bufs[i];
    let file = matches!(b.loc, Loc::File { .. });
    if b.kind != Kind::File || !b.dirty {
        if file && b.kind == Kind::File {
            // TRANSLATORS: Grimacs's echo area (Emacs's words) after C-x C-s on a file with no unsaved edits. Keep the
            // parentheses. One line of about 1000 px at 44 px.
            echo(a, tr("(No changes need to be saved)"));
        }
        return;
    }
    let rel = match &b.loc {
        Loc::File { shown, .. } => shown.clone(),
        Loc::Config(n) => format!("/grimacs/{n}"),
        _ => b.rel().to_string(),
    };
    let name = b.name.clone();
    crate::grimacsrun::save_hook(a, false);
    let Some(i) = g::buf_index(a, &name).filter(|&i| st(a).bufs[i].dirty) else { return };
    let ours = crate::grimacsrun::wrote_text(a, i, &rel);
    match save_asking(a, i, Then::Nothing) {
        Some(true) => {
            // TRANSLATORS: Grimacs's echo area after C-x C-s (Emacs's words): %s is the note's path in Notes (a
            // computer file's, with ~ for home). One line of about 1200 px at 44 px.
            echo(a, &ours.unwrap_or_else(|| cformat!(tr("Wrote %s"), rel.as_str())));
            crate::grimacsrun::save_hook(a, true);
        }
        // (a computer file's failure has said why)
        Some(false) if file => {}
        Some(false) => echo(a, tr("Not saved")),
        None => {}
    }
    g::sync_mode_now(a);
}

/// The buffer C-x b shows on an empty answer: the one shown last but the one in front.
fn switch_default(a: &mut App) -> String {
    let s = st(a);
    let i = recent_other(s, s.cur);
    s.bufs.get(i).map_or_else(String::new, |b| b.name.clone())
}

/// kill-buffer: a note's edits written first (a conflicted one's to its auto-save file); a computer file with
/// unsaved edits asked about first (Emacs's question; yes keeps its edits in its auto-save copy only); the
/// dashboard, *scratch* and *Messages* stay. A buffer whose edits could be written nowhere (the storage full, its
/// folder gone) is kept, with "Not saved": its text is in no file yet.
pub(crate) fn kill_buffer(a: &mut App, i: usize) {
    if i < 3 {
        show(a, i);
        return;
    }
    let b = &st(a).bufs[i];
    if b.kind == Kind::File && b.dirty && matches!(b.loc, Loc::File { .. }) {
        let name = b.name.clone();
        // TRANSLATORS: Grimacs's question (Emacs's words) on C-x k for a file outside Notes with unsaved edits: %s is
        // the buffer's name; yes closes it (its edits stay only in its auto-save copy), no keeps it. Keep "(yes or
        // no)" and the answers yes and no as they are. One line of about 1700 px at 44 px.
        let q = cformat!(tr("Buffer %s modified; kill anyway? (yes or no) "), name.as_str());
        // TRANSLATORS: as "Buffer %s modified; kill anyway? (yes or no) ", when the init file sets use-short-answers:
        // y closes it, n keeps it. Keep "(y or n)" and the answers y and n as they are.
        let short = cformat!(tr("Buffer %s modified; kill anyway? (y or n) "), name.as_str());
        open_yes_or_no(a, Ask::KillModified(name), &q, &short);
        return;
    }
    kill_now(a, i);
}

/// Buffer `i` (not the first three) killed after its edits are written (a computer file's to its auto-save copy).
fn kill_now(a: &mut App, i: usize) {
    if !save_quiet(a, i) {
        echo(a, tr("Not saved"));
        return;
    }
    let b = &st(a).bufs[i];
    if let (Loc::File { real, .. }, false) = (&b.loc, b.dirty) {
        gfile::autosave_remove(real);
    }
    let was = st(a).cur;
    kill_at(a, i);
    if i == was || st(a).cur != was {
        let c = st(a).cur;
        show(a, c);
    } else {
        g::redraw(a);
    }
}

/// *Messages* (C-h e): this visit's echoes, then what the index left out, each with why.
fn messages(a: &mut App) {
    let mut text = st(a).messages.join("\n");
    text.push('\n');
    for (why, rel) in roam_skipped() {
        let f = match why {
            // TRANSLATORS: a line of Grimacs's *Messages*: a file in Notes the node index left out, %s its path; why
            // in parentheses. About 1500 px at 44 px; it wraps.
            RoamSkip::Name => tr("Not indexed (name): %s"),
            // TRANSLATORS: as "Not indexed (name): %s": the file is larger than notes may be.
            RoamSkip::TooBig => tr("Not indexed (over 256 KB): %s"),
            // TRANSLATORS: as "Not indexed (name): %s": a link or a folder where a note was expected.
            RoamSkip::NotRegular => tr("Not indexed (not a file): %s"),
            // TRANSLATORS: as "Not indexed (name): %s": past the number of notes the index holds.
            RoamSkip::PastCap => tr("Not indexed (too many notes): %s"),
            // TRANSLATORS: as "Not indexed (name): %s": a cloud file (Dropbox, iCloud) not downloaded to this computer yet.
            RoamSkip::OnlineOnly => tr("Not indexed (not downloaded yet): %s"),
        };
        text.push_str(&cformat!(f, rel.as_str()));
        text.push('\n');
    }
    special(a, Kind::Messages, "*Messages*", &text, Dialect::Md);
    let s = st(a);
    if let Some(b) = s.bufs.get_mut(s.cur) {
        let n = b.doc.buf.len();
        b.doc.buf.set_caret(n, false);
    }
    if a.scr == ScreenId::Grimacs {
        g::paint_body(a, false, true);
    }
}

/// The title of the buffer in front: its node's, else its name.
fn buffer_title(a: &mut App) -> String {
    let b = cur(a);
    let (rel, caret, name) = (b.rel().to_string(), b.doc.buf.caret(), b.name.clone());
    roam_node_at(&rel, caret).map_or(name, |n| n.title)
}

// ---- find-file, recent files, projects, bookmarks ----

/// C-x C-f: files and folders under notes, from `dir` (`daily/` for C-c n d .).
fn find_file(a: &mut App, dir: &str) {
    if let Some(r) = crate::grimacsrun::far() {
        // TRANSLATORS: Grimacs's C-x C-f prompt on a computer (find-file): a path follows it, starting with the
        // folder (~ the home folder). About 400 px at 44 px.
        open_path_mini(a, Ask::FindFile, tr("Find file: "), r);
        return;
    }
    let files = roam_files();
    let mut folders: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for (rel, _) in files {
        if let Some((d, _)) = rel.rsplit_once('/') {
            let f = format!("{d}/");
            if !folders.contains(&f) {
                folders.push(f);
            }
        }
        names.push(rel);
    }
    folders.sort();
    names.sort();
    let cands = folders.into_iter().chain(names).enumerate().map(|(i, t)| Cand { text: t, note: String::new(), arg: i }).collect();
    // TRANSLATORS: Grimacs's C-x C-f prompt (find-file): the path of a note in Notes, "~/" standing for the Notes
    // folder (keep it). About 600 px at 44 px.
    open_mini(a, Ask::FindFile, tr("Find file: ~/"), dir, cands, true);
}

/// The init file's default-directory on a reader as the flat list's input (`~/journal/` gives `journal/`, which the
/// rows are narrowed by): a folder name Notes may hold, else none. It reads nothing.
fn reader_default_dir(a: &mut App) -> String {
    let Some(d) = st(a).config.vars.default_directory.clone() else { return String::new() };
    let notes = st(a).config.env.notes_shown.clone();
    let rel = d.strip_prefix(notes.as_str()).or_else(|| d.strip_prefix("~/")).unwrap_or(&d).trim_matches('/').to_string();
    if rel.is_empty() || !roam_rel_ok(&rel, false) {
        return String::new();
    }
    format!("{rel}/")
}

/// find-file's answer: a folder goes on into it; a note's path inside notes is visited (a new one made at its first
/// save); anything else is refused.
pub(crate) fn find_file_answer(a: &mut App, text: &str) {
    if let Some(r) = crate::grimacsrun::far() {
        let (_, dir) = prompt_dir(a, r);
        visit_path(a, text, &dir, r, Place::Keep);
        return;
    }
    let t = text.trim();
    if t.ends_with('/') && roam_rel_ok(t.trim_end_matches('/'), false) {
        find_file(a, t);
        return;
    }
    if !roam_rel_ok(t, true) {
        echo(a, note_refusal(t));
        return;
    }
    if roam_dir_ensure().is_err() {
        notes_unusable(a);
        return;
    }
    // (a note in folders not there yet opens too: they are made at its save, when asked)
    if roam_abs_planned(t).is_none() {
        echo(a, tr("Grimacs visits files in Notes only."));
        return;
    }
    visit(a, t, Place::Keep);
}

/// M-x recentf (and the dashboard's row): the last files and pages visited.
fn recentf(a: &mut App) {
    let recent = st(a).ini.recent.clone();
    let mut cands = Vec::new();
    for (i, r) in recent.iter().enumerate() {
        let text = match nav_external_target(r) {
            Some((nb, pid)) => page_desc(nb, pid),
            None => r.clone(),
        };
        cands.push(Cand { text, note: String::new(), arg: i });
    }
    st(a).picks = recent;
    // TRANSLATORS: Grimacs's M-x recentf prompt: the files and pages opened lately. About 600 px at 44 px.
    open_mini(a, Ask::Recent, tr("Open recent: "), "", cands, false);
}

/// A recent entry or a bookmark visited: a note's path in Notes, or (on a computer) a file's path as shown.
pub(crate) fn visit_entry(a: &mut App, v: &str, place: Place) -> bool {
    if roam_rel_ok(v, true) {
        return visit(a, v, place);
    }
    match light::files_reach() {
        Some(r) => visit_path(a, v, r.home(), r, place),
        None => {
            echo(a, tr("Grimacs visits files in Notes only."));
            false
        }
    }
}

/// C-x p p: the notebooks (Grimoire's projects).
fn project(a: &mut App) {
    let mut nbs = Vec::new();
    store_list(&mut nbs);
    let mut cands = Vec::new();
    let mut picks = Vec::new();
    for (i, n) in nbs.iter().enumerate() {
        let text = if n.folder.as_str().is_empty() { n.name.as_str().to_string() } else { format!("{}/{}", n.folder.as_str(), n.name.as_str()) };
        cands.push(Cand { text, note: String::new(), arg: i });
        picks.push(n.id.as_str().to_string());
    }
    st(a).picks = picks;
    // TRANSLATORS: Grimacs's C-x p p prompt (project-switch-project): a notebook to open. About 700 px at 44 px.
    open_mini(a, Ask::Project, tr("Switch to project: "), "", cands, false);
}

fn bookmark_cands(a: &mut App) -> Vec<Cand> {
    st(a).ini.bookmarks.iter().enumerate().map(|(i, b)| Cand { text: b.2.clone(), note: String::new(), arg: i }).collect()
}

/// C-x r m's answer: a bookmark at the caret (one of that name replaced).
fn bookmark_set(a: &mut App, name: &str) {
    if name.is_empty() || !line_ok(name) || name.contains('\t') || cur(a).kind != Kind::File {
        return;
    }
    let rel = match &cur(a).loc {
        Loc::Note(r) => r.clone(),
        Loc::File { shown, .. } => shown.clone(),
        _ => return,
    };
    let at = cur(a).doc.buf.caret();
    let bm = &mut st(a).ini.bookmarks;
    bm.retain(|b| b.2 != name);
    bm.push((at, rel, name.to_string()));
    ini_save(a);
}

/// C-x r l: *Bookmark List*, each bookmark a link to its file.
fn bookmark_list(a: &mut App) {
    let mut text = String::from("Bookmark                  File\n");
    for (_, rel, name) in st(a).ini.bookmarks.clone() {
        text.push_str(&format!("{name:<25} {}\n", link_text(&LinkTo::File(rel.clone(), None), &rel, Dialect::Org)));
    }
    special(a, Kind::BufferList, "*Bookmark List*", &text, Dialect::Org);
}

/// A notebook's page as Grimacs names it: "Notebook / Page name", else "Notebook, page N".
pub(crate) fn page_desc(nb: &str, pid: u32) -> String {
    let mut info = NotebookInfo::default();
    let book = if store_load_info(nb, &mut info) == 0 { info.name.as_str().to_string() } else { nb.to_string() };
    let mut nav = Nav::default();
    nav_load(nb, &mut nav);
    let name = nav_name(&nav, pid).to_string();
    nav_free(&mut nav);
    if !name.is_empty() {
        return format!("{book} / {name}");
    }
    let n = info.page_ids.iter().position(|&p| p == pid).map_or(0, |k| k + 1);
    // TRANSLATORS: a page of a notebook as Grimacs names it when the page has no name: %s the notebook, %d the
    // page's number. Also a new note's link back to the page. About 900 px at 44 px.
    cformat!(tr("%s, page %d"), book.as_str(), n as i32)
}

/// Every buffer written, then notebook `nb` at page `pid` (0: where it was left); its Back comes back here.
fn open_page(a: &mut App, nb: &str, pid: u32) {
    g::grimacs_save_all(a);
    if pid != 0 {
        recent_push(a, &format!("n:{nb}:p{pid}"));
    }
    ini_save(a);
    if !crate::editor::editor_open_from_grimacs(a, nb, pid) {
        // TRANSLATORS: (also) when a page cannot be opened.
        echo(a, tr("Couldn't open page."));
    }
}

// ---- links ----

/// The link the caret is in.
pub(crate) fn link_here(a: &mut App) -> Option<NoteLink> {
    let d = &cur(a).doc;
    link_at(d.buf.text(), d.buf.caret(), d.dialect)
}

/// C-c C-o (org-open-at-point, as Org 9.8.7 has it): the link at the caret followed. Off a link, on a heading's
/// line: the links of its entry (org-offer-links-in-entry: up to the next heading, each once), one followed at
/// once, several offered in the minibuffer as Org lists them ("[1]  description (link)"): a row's digit, or a tap,
/// follows it, RET follows them all, q aborts; none: "No links". Anywhere else: "No link found".
fn open_at_point(a: &mut App) {
    if let Some(l) = link_here(a) {
        follow(a, l.to);
        return;
    }
    let (t, d, at) = here(a);
    let Some(links) = crate::grimacsorg::entry_links(&t, d, at) else {
        // TRANSLATORS: Grimacs's echo area after C-c C-o with the caret on no link and on no heading (Org's own
        // words, org-open-at-point). One line of about 600 px at 44 px.
        echo(a, tr("No link found"));
        return;
    };
    match links.len() {
        // TRANSLATORS: Grimacs's echo area after C-c C-o on a heading whose entry has no link (Org's own words,
        // org-offer-links-in-entry). One line of about 400 px at 44 px.
        0 => echo(a, tr("No links")),
        1 => follow(a, links[0].0.to.clone()),
        _ => {
            // (Org's rows: [n], two spaces, then the description and the link in parentheses, or the link alone)
            let cands = links
                .iter()
                .enumerate()
                .map(|(i, (l, _))| {
                    let n = char::from_u32('0' as u32 + 1 + i as u32).unwrap_or('?');
                    let target = &t[l.target.0..l.target.1];
                    let text = match l.desc {
                        Some((d0, d1)) => format!("[{n}]  {} ({target})", &t[d0..d1]),
                        None => format!("[{n}]  {target}"),
                    };
                    Cand { text, note: String::new(), arg: i }
                })
                .collect();
            let tos = links.into_iter().map(|(l, _)| l.to).collect();
            let from = cur(a).name.clone();
            // TRANSLATORS: Grimacs's minibuffer prompt after C-c C-o on a heading with several links under it, the
            // links listed as rows below (Org's own words, org-offer-links-in-entry): a row's number picks it, RET
            // (the Enter key, keep "RET") follows every one. One line of about 1100 px at 44 px.
            open_mini(a, Ask::OpenLinks(tos, from), tr("Select link to open, RET to open all: "), "", cands, false);
            st(a).mini.pick = true;
        }
    }
}

/// org-offer-links-in-entry's answer: a row (a tap, or its digit typed), every row (RET) each followed from the
/// buffer they are in, q: "Abort", any other key: "Invalid link selection".
fn open_links_answer(a: &mut App, links: Vec<LinkTo>, from: String, e: MiniEnd) {
    let n = match e {
        MiniEnd::Pick(usize::MAX, _) => {
            for to in links {
                if let Some(i) = g::buf_index(a, &from) {
                    if st(a).cur != i {
                        show(a, i);
                    }
                }
                follow(a, to);
            }
            return;
        }
        MiniEnd::Pick(i, _) => i as i64 + 1,
        MiniEnd::Input(c) if c == "q" => {
            // TRANSLATORS: Grimacs's echo area after q at C-c C-o's choice of links (Org's own word). One short word.
            echo(a, tr("Abort"));
            return;
        }
        // (Org reads one character: its code past '0')
        MiniEnd::Input(c) if c.chars().count() == 1 => c.chars().next().map_or(0, |c| c as i64 - '0' as i64),
        _ => 0,
    };
    match usize::try_from(n - 1).ok().and_then(|i| links.get(i)) {
        Some(to) => follow(a, to.clone()),
        // TRANSLATORS: Grimacs's echo area after a key at C-c C-o's choice of links that names none of them (Org's
        // own words). One line of about 700 px at 44 px.
        None => echo(a, tr("Invalid link selection")),
    }
}

/// A tap on a link (the offset of its start).
pub(crate) fn follow_at(a: &mut App, at: usize) {
    let d = &cur(a).doc;
    if let Some(l) = link_at(d.buf.text(), at, d.dialect) {
        follow(a, l.to);
    }
}

/// The place in front pushed on the mark ring (C-c & comes back to it).
fn push_mark(a: &mut App) {
    let (name, at) = (cur(a).name.clone(), cur(a).doc.buf.caret());
    let m = &mut st(a).marks;
    m.push((name, at));
    if m.len() > MARKS_MAX {
        m.remove(0);
    }
}

/// C-c &: back to the last place a link was followed from.
fn mark_ring_goto(a: &mut App) {
    let Some((name, at)) = st(a).marks.pop() else { return };
    let Some(i) = g::buf_index(a, &name) else { return };
    show(a, i);
    let c = st(a).cur;
    let b = &mut st(a).bufs[c];
    let at = at.min(b.doc.buf.len());
    b.doc.buf.set_caret(at, false);
    g::paint_body(a, false, true);
}

/// A link followed (DESIGN 1.6): a node, a page, a title, a file inside notes, a web address.
pub(crate) fn follow(a: &mut App, to: LinkTo) {
    match to {
        LinkTo::Node(id) => {
            push_mark(a);
            open_node(a, &id);
        }
        LinkTo::Page(nb, pid) => open_page(a, &nb, pid),
        LinkTo::Title(t) => match roam_resolve_title(&t) {
            Some(n) => {
                push_mark(a);
                visit(a, &n.file, Place::At(n.pos));
            }
            None => ask_create_title(a, &t),
        },
        LinkTo::File(path, search) => {
            if let Some(r) = light::files_reach() {
                // (a computer: from the buffer's folder as prompt_dir has it, through expand and locate; `~`,
                // absolute and outside Notes followed; a file that is not there opens as a new one)
                let (_, dir) = prompt_dir(a, r);
                push_mark(a);
                visit_path(a, &path, &dir, r, search.map_or(Place::Keep, Place::Search));
                return;
            }
            let folder = if cur(a).kind == Kind::File { cur(a).folder.clone() } else { String::new() };
            match roam_resolve_rel(&folder, &path) {
                Some(rel) if roam_abs_of(&rel).is_some() => {
                    push_mark(a);
                    visit(a, &rel, search.map_or(Place::Keep, Place::Search));
                }
                _ => {
                    // TRANSLATORS: Grimacs's echo area when a link or C-x C-f names a file outside the Notes
                    // folder, which Grimacs never opens. One line of about 1100 px at 44 px.
                    echo(a, tr("Grimacs visits files in Notes only."));
                }
            }
        }
        LinkTo::Web(url) => {
            let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
            if scheme == "shell" || scheme == "elisp" {
                // TRANSLATORS: Grimacs's echo area when an Org link would run a command (shell: and elisp: links,
                // which Emacs can run): Grimacs never does. Keep "shell:" and "elisp:". One line of about 1100 px at
                // 44 px.
                echo(a, tr("Grimacs never runs shell: or elisp: links."));
                return;
            }
            if !(sys_opens_links() && sys_open_link(&url)) {
                // TRANSLATORS: (also) a text note's: a web address is opened on a computer, not on the device.
                echo(a, tr("Web links open on your computer."));
            }
        }
    }
}

/// "No node “%s”. Create it? (y or n)".
fn ask_create_title(a: &mut App, title: &str) {
    // TRANSLATORS: Grimacs's question when a title link names no note yet: %s the title; y makes the note. Keep
    // "(y or n)" as it is. One line of about 1500 px at 44 px.
    let q = cformat!(tr("No node “%s”. Create it? (y or n)"), title);
    open_yn(a, Ask::CreateTitle(title.to_string()), &q);
}

/// Node `id` visited at its heading. False ("No node with ID %s") when there is none.
fn open_node(a: &mut App, id: &str) -> bool {
    match roam_node(id) {
        Some(n) => visit(a, &n.file, Place::At(n.pos)),
        None => {
            // TRANSLATORS: Grimacs's echo area when an id: link names no note: %s the id. One line of about 1500 px
            // at 44 px.
            echo(a, &cformat!(tr("No node with ID %s"), id));
            false
        }
    }
}

/// C-c C-l's answer: the link written for the buffer's dialect, in place of the link the caret was in (or the
/// selection).
fn insert_link(a: &mut App, target: &str, desc: &str, range: Option<(usize, usize)>) {
    let to = match target.split_once(':') {
        Some(("id", x)) => LinkTo::Node(x.to_string()),
        Some(("roam", x)) => LinkTo::Title(x.to_string()),
        Some(("file", x)) => match x.split_once("::") {
            Some((p, s)) => LinkTo::File(p.to_string(), Some(s.to_string())),
            None => LinkTo::File(x.to_string(), None),
        },
        Some(("grimoire", x)) => match nav_external_target(x) {
            Some((nb, pid)) => LinkTo::Page(nb.to_string(), pid),
            None => LinkTo::Web(target.to_string()),
        },
        _ => LinkTo::Web(target.to_string()),
    };
    let d = cur(a).doc.dialect;
    let link = link_text(&to, desc, d);
    let (s0, s1) = range.unwrap_or_else(|| cur(a).doc.buf.selection());
    if g::may_edit(a) && textdoc_replace(&mut cur(a).doc, s0, s1, &link, now_ms()) {
        g::after(a, Did::Edited);
    }
}

// ---- isearch ----

/// The match of `q` from `start` selected (the caret at its end).
pub(crate) fn isearch_at(a: &mut App, q: &str, start: usize, back: bool) {
    if q.is_empty() {
        cur(a).doc.buf.set_caret(start, false);
        g::paint_body(a, false, true);
        return;
    }
    let found = textdoc_find(&mut cur(a).doc, q, start, back);
    // (narrowed: a match outside the narrowing is none)
    let nr = cur(a).doc.buf.narrow();
    let found = found.filter(|&(s, e)| nr.is_none_or(|(x, y)| x <= s && e <= y));
    if let Some((s, e)) = found {
        let b = &mut cur(a).doc.buf;
        b.set_caret(s, false);
        b.set_caret(e, true);
        g::paint_body(a, false, true);
    }
}

/// C-s or C-r again while searching: the next or previous match.
pub(crate) fn isearch_step(a: &mut App, back: bool) {
    let q = st(a).mini.input.text().to_string();
    let (s0, s1) = cur(a).doc.buf.selection();
    st(a).ask = Ask::Isearch(back, if back { s0 } else { s1 });
    isearch_at(a, &q, if back { s0 } else { s1 }, back);
}

// ---- nodes and capture ----

/// node-find's candidates (the nodes, then the named pages) as the index has them now: made again only when the
/// index, the notebooks' index, the notes folder or the language moved since they were last made (#606), and
/// handed to the minibuffer with their folded texts. The index is waited for (up to 300 ms) only while it has
/// nothing from before: no cache was read and no pass has ended; else its pass goes on on idle ticks and the rows
/// follow it (cmd::tick).
pub(crate) fn node_cands(a: &mut App) {
    if !roam_complete() && !roam_warm() {
        roam_sync_now(300);
    }
    crate::libindex::libindex_load();
    // TRANSLATORS: (also) a page of a notebook.
    let page = tr("Page");
    let tmpl = st(a).config.vars.node_template.clone();
    let cols = if tmpl.is_plain() { 0 } else { g::mini_cols(a) };
    let key = g::NodeRowsKey { roam: roam_generation(), books: crate::libindex::libindex_generation(), dir: roam_dir(), page: page.to_string(), tmpl, cols };
    let s = st(a);
    if s.node_rows.as_ref().is_none_or(|r| r.key != key) {
        let c = roam_candidates("", true);
        let mut cands: Vec<Cand> = c.iter().enumerate().map(|(i, c)| Cand { text: c.text.clone(), note: if matches!(c.kind, CandidateKind::Page { .. }) { page.to_string() } else { String::new() }, arg: i }).collect();
        let looks = node_looks(&key.tmpl, key.cols, &mut cands);
        let keys = std::rc::Rc::new(FoldKeys::of(cands.iter().map(|c| c.text.as_str())));
        s.cands = c;
        s.node_rows = Some(g::NodeRows { key: key.clone(), cands, keys, looks });
    }
    let rows = s.node_rows.as_ref().unwrap();
    let (cands, keys, looks) = (rows.cands.clone(), rows.keys.clone(), rows.looks.clone());
    s.roam_gen = key.roam;
    mini_set_cands(&mut s.mini, cands, Some(keys));
    crate::grimacsmini::mini_set_looks(&mut s.mini, looks);
    if s.mini.open {
        g::mini_refresh(a);
    }
    index_notice(a);
}

/// org-roam-node-display-template's rows (#610): each node's row made once per index generation, its text what the
/// minibuffer matches (put in the candidate), its look what is drawn. None for `${title}` (the rows are the titles).
fn node_looks(t: &crate::roamdisplay::NodeTemplate, cols: usize, cands: &mut [Cand]) -> Option<std::rc::Rc<Vec<crate::grimacsmini::Look>>> {
    if t.is_plain() {
        return None;
    }
    let mut looks = Vec::with_capacity(cands.len());
    let width = cols.saturating_sub(1);
    roam_each_node_text(&mut |n, text| {
        let i = looks.len();
        // (the rows come in the candidates' order: a node's row is the candidate's when its text is the same)
        if cands.get(i).is_none_or(|c| c.text != text) {
            return;
        }
        // (made for every node: the candidate's text, the title, moves into the look, and a row with no field cut
        // short is the candidate's text only)
        let (shown, matched, gray) = crate::roamdisplay::node_row_parts(t, n, text, width);
        let (shown, matched) = match matched {
            Some(m) => (shown, m),
            None => (String::new(), shown),
        };
        let name = std::mem::replace(&mut cands[i].text, matched);
        looks.push(crate::grimacsmini::Look { shown, gray, name });
    });
    Some(std::rc::Rc::new(looks))
}

/// "Indexing notes… %d/%d" while the index is building.
fn index_notice(a: &mut App) {
    if !roam_complete() {
        let (n, total) = roam_progress();
        // TRANSLATORS: Grimacs's echo area while the notes are read for the first time: %d notes read of %d.
        // One line of about 800 px at 44 px.
        echo(a, &cformat!(tr("Indexing notes… %d/%d"), n as i32, total as i32));
    }
}

/// C-c n f (node-find), M-x org-roam-capture, and M-x grimacs-capture-markdown (`md`): "Node: ".
fn node_find(a: &mut App, md: bool) {
    // TRANSLATORS: Grimacs's C-c n f and C-c n i prompt (org-roam's): a note's title. About 400 px at 44 px.
    open_mini(a, Ask::NodeFind(md), tr("Node: "), "", Vec::new(), true);
    node_cands(a);
}

/// C-c n i: "Node: " with the selection as the input (and the link's description). Where there is no text to put a
/// link in (the start screen, dread, the backlinks buffer...), the node asked for by name is opened, a new one made,
/// as C-c n f does (#550).
fn node_insert(a: &mut App) {
    let k = cur(a).kind;
    if k != Kind::File && k != Kind::Scratch {
        node_find(a, false);
        return;
    }
    let (s0, s1) = cur(a).doc.buf.selection();
    let sel = cur(a).doc.buf.text()[s0..s1].to_string();
    open_mini(a, Ask::NodeInsert(s0, s1), tr("Node: "), sel.lines().next().unwrap_or(""), Vec::new(), true);
    node_cands(a);
}

fn node_find_answer(a: &mut App, e: &MiniEnd, md: bool) {
    match e {
        MiniEnd::Pick(i, _) => match st(a).cands.get(*i).map(|c| c.kind.clone()) {
            Some(CandidateKind::Node { id, .. }) => {
                open_node(a, &id);
            }
            Some(CandidateKind::Page { nb, pid }) => open_page(a, &nb, pid),
            None => {}
        },
        MiniEnd::Create(t) | MiniEnd::Input(t) => {
            let t = t.trim();
            if t.is_empty() {
                return;
            }
            if !md && crate::grimacscapture::create(a, t, crate::grimacscapture::Fin::FindFile) {
                return;
            }
            let template = if md { Template::Markdown } else { Template::Default };
            capture(a, NewNode { title: t.to_string(), template, ..Default::default() }, None);
        }
        _ => {}
    }
}

fn node_insert_answer(a: &mut App, e: &MiniEnd, s0: usize, s1: usize) {
    let name = cur(a).name.clone();
    let sel = cur(a).doc.buf.text().get(s0..s1).unwrap_or("").to_string();
    match e {
        MiniEnd::Pick(i, text) => {
            let (to, desc) = match st(a).cands.get(*i).map(|c| c.kind.clone()) {
                // (the node's title, or the alias picked: a display template's row is not the description)
                Some(CandidateKind::Node { id, .. }) => (LinkTo::Node(id), if sel.is_empty() { st(a).cands.get(*i).map_or_else(|| text.clone(), |c| c.text.clone()) } else { sel }),
                Some(CandidateKind::Page { nb, pid }) => (LinkTo::Page(nb, pid), text.clone()),
                None => return,
            };
            let d = cur(a).doc.dialect;
            let link = link_text(&to, &desc, d);
            if g::may_edit(a) && textdoc_replace(&mut cur(a).doc, s0, s1, &link, now_ms()) {
                g::after(a, Did::Edited);
            }
        }
        MiniEnd::Create(t) | MiniEnd::Input(t) => {
            let t = t.trim();
            if t.is_empty() {
                return;
            }
            let desc = if sel.is_empty() { t.to_string() } else { sel };
            if crate::grimacscapture::create(a, t, crate::grimacscapture::Fin::InsertLink(name.clone(), s0, s1, desc.clone())) {
                return;
            }
            capture(a, NewNode { title: t.to_string(), ..Default::default() }, Some((name, s0, s1, desc)));
        }
        _ => {}
    }
}

/// A new node made (its file at once, O_EXCL) and opened as a capture buffer, the caret where typing starts.
/// `insert`: node-insert's buffer, range and description, for the link put in at C-c C-c.
fn capture(a: &mut App, n: NewNode, insert: Option<(String, usize, usize, String)>) {
    let created = match roam_create(&n) {
        Ok(c) => c,
        Err(_) => {
            // TRANSLATORS: (also) when a new note cannot be made.
            echo(a, tr("Couldn't make note."));
            return;
        }
    };
    if !visit(a, &created.rel, Place::At(created.caret)) {
        return;
    }
    let s = st(a);
    let i = s.cur;
    s.bufs[i].capture = Some(Capture { id: created.id, title: n.title, insert, tpl: None });
    g::redraw(a);
}

/// C-c C-c in a capture buffer (once saved): capture mode left; node-insert's link put in where it was asked for.
fn finish_capture(a: &mut App) {
    let s = st(a);
    let i = s.cur;
    let Some(c) = s.bufs[i].capture.take() else { return };
    // (the save told the index of the new node; the rest of a pass is waited for only with nothing from before)
    if !roam_warm() {
        roam_sync_now(300);
    }
    if c.tpl.is_some() {
        crate::grimacscapture::finish(a, c);
        return;
    }
    if let Some((name, s0, s1, desc)) = c.insert {
        if let Some(j) = g::buf_index(a, &name) {
            show(a, j);
            let d = cur(a).doc.dialect;
            let link = link_text(&LinkTo::Node(c.id), &desc, d);
            let n = cur(a).doc.buf.len();
            if g::may_edit(a) && textdoc_replace(&mut cur(a).doc, s0.min(n), s1.min(n), &link, now_ms()) {
                g::after(a, Did::Edited);
            }
            return;
        }
    }
    g::redraw(a);
}

/// C-c C-k in a capture buffer: its new file deleted, nothing inserted ("Capture aborted").
fn capture_kill(a: &mut App) {
    let i = st(a).cur;
    if crate::grimacscapture::abort(a, i) {
        return;
    }
    let Some(c) = st(a).bufs[i].capture.clone() else { return };
    let rel = st(a).bufs[i].rel().to_string();
    if let Some(abs) = roam_abs_of(&rel) {
        if std::fs::symlink_metadata(&abs).is_ok_and(|m| m.file_type().is_file()) {
            let _ = std::fs::remove_file(&abs);
        }
    }
    if let Some(auto) = roam_autosave_of(&rel) {
        let _ = std::fs::remove_file(auto);
    }
    roam_note_gone(&rel);
    st(a).ini.recent.retain(|r| *r != rel);
    let back = c.insert.map(|x| x.0);
    kill_at(a, i);
    let to = back.and_then(|n| g::buf_index(a, &n)).unwrap_or(st(a).cur);
    show(a, to);
    // TRANSLATORS: Grimacs's echo area after C-c C-k in a new note: the note was deleted. About 500 px at 44 px.
    echo(a, tr("Capture aborted"));
}

/// C-c n c: a chord chart's three questions; in a chord chart, where they export.
fn chord_chart(a: &mut App) {
    let text = cur(a).doc.buf.text();
    let chart = text.lines().any(|l| l.len() >= 13 && l.as_bytes()[..13].eq_ignore_ascii_case(b"#+chart_name:"));
    if chart {
        // TRANSLATORS: Grimacs's echo area for C-c n c in a chord chart: charts are exported to a PDF by the
        // computer's own Emacs (C-c C-e C is its key there; keep it). One line of about 1500 px at 44 px.
        echo(a, tr("Chord charts export on your computer (C-c C-e C)."));
        return;
    }
    // TRANSLATORS: Grimacs's chord chart, its first question: the song's name. About 500 px at 44 px.
    open_mini(a, Ask::Song, tr("Song: "), "", Vec::new(), false);
}

/// C-c n g: the Graph of all notebooks at the node at point.
fn graph(a: &mut App) {
    let (rel, at) = (cur(a).rel().to_string(), cur(a).doc.buf.caret());
    let id = roam_node_at(&rel, at).map(|n| n.id).unwrap_or_default();
    g::grimacs_save_all(a);
    if !crate::library::library_graph_from_grimacs(a, &id) {
        // TRANSLATORS: Grimacs's echo area for C-c n g while the Graph cannot show notes yet. About 400 px at 44 px.
        echo(a, tr("No Graph yet."));
    }
}

/// Tags, aliases and refs: the question (taking away offers the node's own).
fn value_ask(a: &mut App, key: RoamKey, add: bool) {
    if cur(a).kind != Kind::File {
        return;
    }
    let (text, d, at) = here(a);
    if d == Dialect::Md {
        // (a `.md` node's aliases, tags and refs are read only: DESIGN 8's fifth cut, for the zip)
        let what = match key {
            RoamKey::Alias => "alias",
            RoamKey::Tag => "tag",
            RoamKey::Ref => "ref",
        };
        let name = format!("org-roam-{what}-{}", if add { "add" } else { "remove" });
        echo(a, &cformat!(tr("%s is undefined"), name.as_str()));
        return;
    }
    let cands = if add { Vec::new() } else { roam_values(&text, d, at, key).into_iter().enumerate().map(|(i, v)| Cand { text: v, note: String::new(), arg: i }).collect() };
    let p = match key {
        // TRANSLATORS: Grimacs's prompt for a node's tags (org-roam-tag-add and -remove). About 400 px at 44 px.
        RoamKey::Tag => tr("Tags: "),
        // TRANSLATORS: Grimacs's prompt for a node's other title (org-roam-alias-add and -remove). About 400 px.
        RoamKey::Alias => tr("Alias: "),
        // TRANSLATORS: Grimacs's prompt for a node's reference, a web address or a citation key (org-roam-ref-add
        // and -remove). About 400 px at 44 px.
        RoamKey::Ref => tr("Ref: "),
    };
    open_mini(a, Ask::Value(key, add), p, "", cands, false);
}

fn value_answer(a: &mut App, key: RoamKey, add: bool, v: &str) {
    if v.is_empty() {
        return;
    }
    let (text, d, at) = here(a);
    let e = if add { roam_add_value(&text, d, at, key, v) } else { roam_remove_value(&text, d, at, key, v) };
    apply_edits(a, &e, None);
}

/// M-x recover-this-file: the auto-save file's text put in the buffer, one undo step.
fn recover(a: &mut App) {
    if cur(a).kind != Kind::File {
        return;
    }
    let auto = match &cur(a).loc {
        Loc::File { real, .. } => gfile::autosave_path(real),
        _ => {
            let rel = cur(a).rel().to_string();
            let Some(auto) = roam_autosave_of(&rel) else { return };
            auto
        }
    };
    let Some(bytes) = read_file_max(&auto, TEXT_MAX) else { return };
    let Some((d, _)) = textdoc_open(&bytes, cur(a).doc.dialect, true) else { return };
    let n = cur(a).doc.buf.len();
    if g::may_edit(a) && textdoc_replace(&mut cur(a).doc, 0, n, d.buf.text(), now_ms()) {
        cur(a).doc.buf.set_caret(0, false);
        g::after(a, Did::Edited);
    }
}

// ---- the dashboard's items and the entry points ----

/// A dashboard item: projects, bookmarks, recent files, the init file, the guide.
pub(crate) fn dash_item(a: &mut App, i: usize) {
    match i {
        0 => project(a),
        1 => run(a, Cmd::BookmarkJump),
        2 => recentf(a),
        3 => run(a, Cmd::FindInit),
        _ => run(a, Cmd::Guide),
    }
}

/// grimacs_open_target's (and a followed target's): `id:X`, `roam:<Title>` or `file:<rel>[::search]` only.
/// `from`: Grimacs comes to the front (opened from there when it was not).
pub(crate) fn open_target(a: &mut App, target: &str, from: Option<g::GrimacsFrom>) -> bool {
    enum T {
        Node(crate::roam::RoamNode),
        Title(String),
        File(String, Option<String>),
    }
    let t = if let Some(id) = target.strip_prefix("id:") {
        match roam_node(id) {
            Some(n) => T::Node(n),
            None => {
                echo_any(a, &cformat!(tr("No node with ID %s"), id));
                return false;
            }
        }
    } else if let Some(title) = target.strip_prefix("roam:") {
        match roam_resolve_title(title) {
            Some(n) => T::Node(n),
            None => T::Title(title.to_string()),
        }
    } else if let Some(f) = target.strip_prefix("file:") {
        let (rel, search) = match f.split_once("::") {
            Some((r, s)) => (r, Some(s.to_string())),
            None => (f, None),
        };
        if !roam_rel_ok(rel, true) || roam_abs_of(rel).is_none() {
            echo_any(a, tr("Grimacs visits files in Notes only."));
            return false;
        }
        T::File(rel.to_string(), search)
    } else {
        echo_any(a, tr("Grimacs visits files in Notes only."));
        return false;
    };
    let switch = from.is_some() && (a.scr != ScreenId::Grimacs || !st(a).open);
    if let Some(f) = from {
        if switch {
            crate::library::library_take_apps_return(a);
            let s = st(a);
            s.from = f;
            s.open = true;
            if !s.ini_read {
                ini_load(a);
            }
        }
    }
    let ok = match t {
        T::Node(n) => visit(a, &n.file, Place::At(n.pos)),
        T::File(rel, s) => visit(a, &rel, s.map_or(Place::Keep, Place::Search)),
        T::Title(title) => {
            ask_create_title(a, &title);
            true
        }
    };
    if switch {
        app_switch(a, ScreenId::Grimacs);
    }
    ok
}

/// An echo while Grimacs may not be in front: a toast then.
fn echo_any(a: &mut App, msg: &str) {
    if a.scr == ScreenId::Grimacs && st(a).open {
        echo(a, msg);
    } else {
        app_toast(a, msg, 3000);
    }
}

/// grimacs_capture_page's: Grimacs opened from the page, asking "Capture note: " with the page's name offered.
pub(crate) fn capture_page(a: &mut App, nb: &str, pid: u32) -> bool {
    if nb.is_empty() || pid == 0 || nb.len() >= STORE_ID_LEN {
        return false;
    }
    let desc = page_desc(nb, pid);
    let offered = desc.split_once(" / ").map_or("", |(_, n)| n).to_string();
    let mut id = FixedStr::<STORE_ID_LEN>::new();
    id.set(nb);
    // (the question set up first, then Grimacs entered once: one full refresh with the keyboard up)
    let switch = a.scr != ScreenId::Grimacs || !st(a).open;
    if switch {
        crate::library::library_take_apps_return(a);
        let s = st(a);
        s.from = g::GrimacsFrom::Page { nb: id, pid };
        s.open = true;
        if !s.ini_read {
            ini_load(a);
        }
    }
    st(a).touch = true;
    // TRANSLATORS: Grimacs's prompt when a page is captured as a new note that links back to it: the note's title
    // (the page's name offered). About 600 px at 44 px.
    open_mini(a, Ask::CaptureNote(nb.to_string(), pid, desc), tr("Capture note: "), &offered, Vec::new(), false);
    if switch {
        app_switch(a, ScreenId::Grimacs);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    // grimacs.ini read strictly: known keys checked (a path outside notes, a bad number, a bad notebook target
    // dropped), unknown keys carried, comments and lines that are no key=value left out; written back the same.
    #[test]
    fn grimacs_ini_reads_strictly_and_carries_unknown_keys() {
        let text = "# Grimoire: whatever\nrecent=a.org\nrecent=../x.org\nrecent=/etc/passwd\nrecent=~/x.org\nrecent=n:20261010-143205-a3f1:p3\nrecent=n:bad id:p3\nbookmark=12,a.org\tHere\nbookmark=x,a.org\tBad\nbookmark=3,../x.org\tOut\nbuffer=5,b.md\nbuffer=7,/etc/passwd\nbuffer=z,c.org\ntranscriber=Someone\nfuture=kept as it is\nno equals sign\n";
        let ini = ini_parse(text);
        assert_eq!(ini.recent, vec!["a.org".to_string(), "n:20261010-143205-a3f1:p3".to_string()]);
        assert_eq!(ini.bookmarks, vec![(12, "a.org".to_string(), "Here".to_string())]);
        assert_eq!(ini.buffers, vec![(5, "b.md".to_string())]);
        assert_eq!(ini.transcriber, "Someone");
        assert_eq!(ini.unknown, vec!["future=kept as it is".to_string()]);
        let out = ini_text(&ini);
        assert!(out.starts_with(INI_HEAD));
        assert!(out.contains("recent=a.org\n") && out.contains("bookmark=12,a.org\tHere\n") && out.contains("buffer=5,b.md\n"));
        assert!(out.contains("transcriber=Someone\n") && out.ends_with("future=kept as it is\n"));
        assert!(!out.contains("passwd") && !out.contains("../") && !out.contains("~/") && !out.contains("no equals"));
        // (read back, the same)
        let mut again = ini_parse(&out);
        again.written.clear();
        assert_eq!(again, Ini { written: String::new(), ..ini.clone() });
    }

    // A computer's keys (docs/GRIMACS.md 2.11): `file-recent=`, `file-buffer=` and `file-bookmark=` read strictly
    // where files_reach is Some, written back in place; elsewhere carried as they are; RECENT_MAX of both kinds.
    #[test]
    fn grimacs_ini_file_keys() {
        let text = "recent=a.org\nfile-recent=~/docs/plan.txt\nfile-recent=/etc/hosts\nfile-recent=~root/x\nfile-recent=rel/x.txt\nfile-bookmark=3,~/docs/plan.txt\tPlan\nfile-buffer=9,~/docs/plan.txt\nfile-buffer=x,~/y\n";
        light::test_files_reach(Some(None));
        let reader = ini_parse(text);
        assert_eq!(reader.recent, vec!["a.org".to_string()]);
        assert_eq!(reader.unknown.len(), 7, "carried as they are");
        assert!(ini_text(&reader).contains("file-bookmark=3,~/docs/plan.txt\tPlan\n"));
        let home = gfile::tests::scratch("inikeys");
        light::test_files_reach(Some(Some(gfile::tests::reach_at(&home, false))));
        let ini = ini_parse(text);
        assert_eq!(ini.recent, ["a.org", "~/docs/plan.txt", "/etc/hosts"]);
        assert_eq!(ini.bookmarks, vec![(3, "~/docs/plan.txt".to_string(), "Plan".to_string())]);
        assert_eq!(ini.file_buffers, vec![(9, "~/docs/plan.txt".to_string())]);
        assert!(ini.unknown.is_empty());
        let out = ini_text(&ini);
        assert!(out.contains("recent=a.org\nfile-recent=~/docs/plan.txt\nfile-recent=/etc/hosts\n"), "{out}");
        assert!(out.contains("file-bookmark=3,~/docs/plan.txt\tPlan\n") && out.contains("file-buffer=9,~/docs/plan.txt\n"));
        let mut again = ini_parse(&out);
        again.written.clear();
        assert_eq!(again, Ini { written: String::new(), ..ini.clone() });
        let many: String = (0..60).map(|i| format!("recent=n{i}.org\nfile-recent=~/f{i}.txt\n")).collect();
        assert_eq!(ini_parse(&many).recent.len(), RECENT_MAX, "both kinds together");
        light::test_files_reach(None);
        let _ = std::fs::remove_dir_all(&home);
    }

    // A hundred recent entries at most, each once; a bookmark with no name takes its path; past 64 KiB the oldest
    // bookmarks are left out of what is written.
    #[test]
    fn grimacs_ini_limits() {
        let text: String = (0..120).map(|i| format!("recent=n{i}.org\nrecent=n{i}.org\n")).collect();
        let ini = ini_parse(&text);
        assert_eq!(ini.recent.len(), RECENT_MAX);
        assert_eq!(ini.recent[0], "n0.org");
        let ini = ini_parse("bookmark=4,dir/x.md\t\n");
        assert_eq!(ini.bookmarks, vec![(4, "dir/x.md".to_string(), "dir/x.md".to_string())]);
        let mut big = Ini::default();
        for i in 0..3000 {
            big.bookmarks.push((i, format!("note{i}.org"), format!("a fairly long bookmark name number {i}")));
        }
        let out = ini_text(&big);
        assert!(out.len() <= INI_MAX);
        assert!(out.contains("number 2999\n") && !out.contains("number 0\n"));
    }

    // Eviction: the file buffer shown least recently that is saved, never the one in front, a capture's, one with
    // edits or one in conflict; none when every other one has edits.
    #[test]
    fn eviction_picks_the_least_recently_shown_saved_buffer() {
        let mk = |name: &str, kind: Kind, shown: u64| Buffer { name: name.into(), kind, shown, ..Default::default() };
        let mut bufs = vec![mk("*dashboard*", Kind::Dashboard, 0), mk("*scratch*", Kind::Scratch, 0), mk("*Messages*", Kind::Messages, 0)];
        for (i, s) in [5u64, 2, 9, 1, 7].iter().enumerate() {
            bufs.push(mk(&format!("f{i}.org"), Kind::File, *s));
        }
        // f3 (shown 1) is the oldest
        assert_eq!(evict_pick(&bufs, 0), Some(6));
        bufs[6].dirty = true;
        assert_eq!(evict_pick(&bufs, 0), Some(4));
        bufs[4].conflict = true;
        assert_eq!(evict_pick(&bufs, 0), Some(3));
        bufs[3].capture = Some(Capture::default());
        assert_eq!(evict_pick(&bufs, 7), Some(5));
        assert_eq!(evict_pick(&bufs, 5), Some(7));
        bufs[5].dirty = true;
        bufs[7].dirty = true;
        assert_eq!(evict_pick(&bufs, 0), None);
    }

    // The changed-on-disk rule, row by row: as it was; clean and changed (revert); with edits and changed, asked
    // when a question may be put, else kept in conflict (the file never written over).
    #[test]
    fn the_stamp_and_conflict_decisions() {
        let was = (10, 1_000, 7);
        assert_eq!(disk_says(was, was, false, true), DiskSays::Same);
        assert_eq!(disk_says(was, was, true, false), DiskSays::Same);
        // size, time or inode: each is a change (a file swapped in under the same name is a new inode)
        for now in [(11, 1_000, 7), (10, 2_000, 7), (10, 1_000, 8), (0, 0, 0)] {
            assert_eq!(disk_says(was, now, false, true), DiskSays::Revert);
            assert_eq!(disk_says(was, now, false, false), DiskSays::Revert);
            assert_eq!(disk_says(was, now, true, true), DiskSays::Ask);
            assert_eq!(disk_says(was, now, true, false), DiskSays::Keep);
        }
    }

    // A link's ::search: a line number, a heading, or text (case ignored).
    #[test]
    fn a_links_search_finds_its_place() {
        let t = "#+title: X\n\n* One\ntext\n** Two words\nmore Here\n";
        assert_eq!(search_offset(t, "1"), Some(0));
        assert_eq!(search_offset(t, "3"), Some(12));
        assert_eq!(search_offset(t, "99"), None);
        assert_eq!(search_offset(t, "*One"), Some(12));
        assert_eq!(search_offset(t, "*Two words"), Some(23));
        assert_eq!(search_offset(t, "*Three"), None);
        assert_eq!(search_offset(t, "here"), Some(t.find("Here").unwrap()));
    }

    // Names of the buffers, and what grimacs.ini's recent files may name.
    #[test]
    fn dates_and_names() {
        assert_eq!(base_name("daily/2026-12-12.org"), "2026-12-12.org");
        assert_eq!(base_name("a.org"), "a.org");
        assert!(recent_ok("x.md") && recent_ok("n:abc:p4") && !recent_ok("n:abc:p0") && !recent_ok("../x.org") && !recent_ok("x.txt"));
    }
}
