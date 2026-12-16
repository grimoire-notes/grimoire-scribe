//! Grimacs's files beyond Notes, on a computer (Rust only, Grimacs, issue #544; docs/GRIMACS.md 2.11).
//!
//! - A platform whose `files_reach()` is Some is a computer: Grimacs's C-x C-f, dread and saves reach any file the
//!   account may read or write there, through the `FileReach` it hands out. None (the Kindle, the tablet, the
//!   default) keeps Grimacs inside Notes, as roam.rs's rules have it.
//! - Every path here is absolute in the core's form: UTF-8, `/` between names, the root as `split_root` gives it.
//!   The functions take the reach as an argument, so unit tests hand in one over a scratch folder and never touch
//!   the real home.
//! - std only. A Unix-only call sits in a `#[cfg(unix)]` block with a `#[cfg(not(unix))]` fallback.

/// What a computer's platform tells Grimacs about its files. Every path is absolute in the core's form: UTF-8, `/`
/// between names, the root as `split_root` gives it. The defaults are a Unix computer's.
pub trait FileReach: Sync {
    /// `~`: the home folder, absolute, in the core's form, without a trailing `/`.
    fn home(&self) -> &str;
    /// The folder `$XDG_CONFIG_HOME` names, for the init folder's second place: `<home>/.config` by default.
    fn config_home(&self) -> String {
        format!("{}/.config", self.home())
    }
    /// An absolute path's root and the rest: ("/", "Users/me") on Unix (the default); None when `p` is not absolute.
    fn split_root<'a>(&self, p: &'a str) -> Option<(&'a str, &'a str)> {
        p.strip_prefix('/').map(|rest| ("/", rest))
    }
    /// The path with links resolved and `.`/`..` gone, in the core's form; None when it does not exist or is not
    /// UTF-8.
    fn canonical(&self, p: &str) -> Option<String> {
        std::fs::canonicalize(p).ok()?.into_os_string().into_string().ok()
    }
    /// Whether one name may be made: not empty, at most 255 bytes, no NUL or `/`, not `.` or `..` (the default).
    fn name_ok(&self, name: &str) -> bool {
        !name.is_empty() && name.len() <= 255 && name != "." && name != ".." && !name.contains(['\0', '/'])
    }
    /// Names that differ only in case are one name (false by default).
    fn fold_case(&self) -> bool {
        false
    }
    /// A file whose bytes are not on this computer yet, such as a cloud placeholder (false by default).
    fn online_only(&self, real: &str) -> bool {
        let _ = real;
        false
    }
    /// real's ACL and extended attributes carried to tmp before the replace, best effort (nothing by default).
    fn keep_metadata(&self, real: &str, tmp: &str) {
        let _ = (real, tmp);
    }
    /// tmp put in real's place in one step (rename by default).
    fn replace(&self, tmp: &str, real: &str) -> std::io::Result<()> {
        std::fs::rename(tmp, real)
    }
    /// real moved to the system's trash, never deleted for good. Err when it cannot be (always, by default).
    fn trash(&self, real: &str) -> std::io::Result<()> {
        let _ = real;
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// At most this many names in a path, and bytes in it (docs/GRIMACS.md 2.11).
pub const PATH_NAMES_MAX: usize = 32;
pub const PATH_BYTES_MAX: usize = 1024;

/// Why a typed path names no place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `~user`: another user's home (the name)
    OtherUser(String),
    /// a control character, a name the reach does not take, or more than PATH_NAMES_MAX names or PATH_BYTES_MAX
    /// bytes
    BadPath,
}

/// Where the text of a typed path starts again (Emacs's substitute-in-file-name, file-name-shadow-mode shading what
/// is before it): the last position right after a `/` from which the text is `~`, starts with `~/`, or is one
/// `reach.split_root` takes (on Unix, any text starting with `/`: so `//` and `/~/` start again). 0 when none.
pub fn restart_at(input: &str, reach: &dyn FileReach) -> usize {
    let b = input.as_bytes();
    let mut at = 0;
    for i in 1..b.len() {
        if b[i - 1] != b'/' || !input.is_char_boundary(i) {
            continue;
        }
        let rest = &input[i..];
        if rest == "~" || rest.starts_with("~/") || reach.split_root(rest).is_some() {
            at = i;
        }
    }
    at
}

/// `p` joined from a root and names.
fn joined(root: &str, names: &[&str]) -> String {
    let mut p = root.to_string();
    for (k, n) in names.iter().enumerate() {
        if k > 0 && !p.ends_with('/') {
            p.push('/');
        }
        p.push_str(n);
    }
    p
}

/// A typed path as an absolute path in the core's form, folded lexically (Emacs's expand-file-name after
/// substitute-in-file-name): it starts again where restart_at says; `~` and `~/...` are under home; an absolute path
/// stays; anything else is joined to `dir` (an absolute folder); `.` goes and `..` takes the name before it away (at
/// the root it stays the root). Refused: `~user`, a control character, a name `reach.name_ok` refuses, more than
/// PATH_NAMES_MAX names or PATH_BYTES_MAX bytes. `$VAR` stays as it is.
pub fn expand(typed: &str, dir: &str, reach: &dyn FileReach) -> Result<String, Refusal> {
    let t = &typed[restart_at(typed, reach)..];
    if t.chars().any(char::is_control) {
        return Err(Refusal::BadPath);
    }
    let whole: String;
    let full = if t == "~" || t.starts_with("~/") {
        whole = format!("{}{}", reach.home(), &t[1..]);
        whole.as_str()
    } else if let Some(user) = t.strip_prefix('~') {
        return Err(Refusal::OtherUser(user.split('/').next().unwrap_or("").to_string()));
    } else if reach.split_root(t).is_some() {
        t
    } else {
        whole = format!("{}/{}", dir.trim_end_matches('/'), t);
        whole.as_str()
    };
    let (root, rest) = reach.split_root(full).ok_or(Refusal::BadPath)?;
    let mut names: Vec<&str> = Vec::new();
    for n in rest.split('/') {
        match n {
            "" | "." => {}
            ".." => {
                names.pop();
            }
            n => {
                if !reach.name_ok(n) {
                    return Err(Refusal::BadPath);
                }
                names.push(n);
            }
        }
    }
    let p = joined(root, &names);
    if names.len() > PATH_NAMES_MAX || p.len() > PATH_BYTES_MAX {
        return Err(Refusal::BadPath);
    }
    Ok(p)
}

/// `p` with the home folder written `~` (Emacs's abbreviate-file-name): `~` for home itself, `~/rest` inside it,
/// else `p` as it is. Case folded where the reach folds it.
pub fn abbreviate(p: &str, reach: &dyn FileReach) -> String {
    let home = reach.home().trim_end_matches('/');
    match strip_folder(p, home, reach.fold_case()) {
        Some("") => "~".to_string(),
        Some(rest) => format!("~/{rest}"),
        None => p.to_string(),
    }
}

/// What follows `base` and its `/` in `p` ("" for `base` itself); None when `p` is not `base` or inside it. Case
/// folded with `fold`.
pub fn strip_folder<'a>(p: &'a str, base: &str, fold: bool) -> Option<&'a str> {
    let base = base.trim_end_matches('/');
    if p.len() < base.len() || !p.is_char_boundary(base.len()) {
        return None;
    }
    let (head, rest) = p.split_at(base.len());
    let same = if fold { head.to_lowercase() == base.to_lowercase() } else { head == base };
    if !same {
        return None;
    }
    if rest.is_empty() {
        Some("")
    } else {
        // (the root, "/" made "": every absolute path is inside it, as with any other folder)
        rest.strip_prefix('/')
    }
}

/// A path's real place: `reach.canonical` of it when it is there; for a path that is not there yet, the deepest
/// folder on its way that is there made canonical, with the missing names after it, and how many are missing.
/// None when a file stands where a folder is needed, or the path is a link to nothing.
pub fn real_of(lexical: &str, reach: &dyn FileReach) -> Option<(String, usize)> {
    if let Some(c) = reach.canonical(lexical) {
        return Some((c, 0));
    }
    if std::fs::symlink_metadata(lexical).is_ok() {
        // (there, and canonical fails: a link to nothing, or a loop)
        return None;
    }
    let (root, rest) = reach.split_root(lexical)?;
    let names: Vec<&str> = rest.split('/').filter(|n| !n.is_empty()).collect();
    for k in (0..names.len()).rev() {
        let at = joined(root, &names[..k]);
        if std::fs::symlink_metadata(&at).is_err() {
            continue;
        }
        let c = reach.canonical(&at)?;
        if !std::fs::metadata(&c).is_ok_and(|m| m.is_dir()) {
            return None;
        }
        let mut p = c;
        for n in &names[k..] {
            if !p.ends_with('/') {
                p.push('/');
            }
            p.push_str(n);
        }
        return Some((p, names.len() - k));
    }
    None
}

/// Grimoire's data folder, made canonical (as it is written when it cannot be).
fn data_real(reach: &dyn FileReach) -> String {
    let root = crate::store::store_root();
    reach.canonical(&root).unwrap_or_else(|| root.trim_end_matches('/').to_string())
}

/// Whether `real` (a canonical path) is Grimoire's data folder or inside it, where Grimacs on a computer opens
/// nothing but notes for writing (docs/GRIMACS.md 2.11; the data folder's own files open read only).
pub fn inside_data(real: &str, reach: &dyn FileReach) -> bool {
    strip_folder(real, &data_real(reach), reach.fold_case()).is_some()
}

/// Where a typed path leads on a computer (docs/GRIMACS.md 2.11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Located {
    /// a note: its path relative to Notes, under roam.rs's rules (its folders may still be missing)
    Note(String),
    /// inside the data folder, not a note: opened read only. `notes`: inside Notes (a file that is no note there)
    ReadOnly { shown: String, real: String, notes: bool },
    /// a file outside the data folder, there or not yet, and how many of its folders are missing (0: its folder is
    /// there)
    File { shown: String, real: String, missing: usize },
    /// a folder that is there (dread opens it)
    Folder { shown: String, real: String },
}

/// A typed path's place: expand, then the real place (links resolved); inside Notes, a path roam.rs takes as a
/// note is a Note (else read only); elsewhere in the data folder, read only; else a file (or a folder) of the
/// computer, shown with `~`. Refused as expand refuses, and when no real place can be found (a file where a folder
/// is needed, a link to nothing).
pub fn locate(typed: &str, dir: &str, reach: &dyn FileReach) -> Result<Located, Refusal> {
    let lexical = expand(typed, dir, reach)?;
    let (real, missing) = real_of(&lexical, reach).ok_or(Refusal::BadPath)?;
    let shown = abbreviate(&lexical, reach);
    let fold = reach.fold_case();
    if missing == 0 && std::fs::metadata(&real).is_ok_and(|m| m.is_dir()) {
        return Ok(Located::Folder { shown, real });
    }
    if let Some(rest) = reach.canonical(&crate::roam::roam_dir()).and_then(|n| strip_folder(&real, &n, fold).map(str::to_string)) {
        let note = crate::roam::roam_rel_ok(&rest, true) && (crate::roam::roam_abs_of(&rest).is_some() || crate::roam::roam_abs_planned(&rest).is_some());
        return Ok(if note { Located::Note(rest) } else { Located::ReadOnly { shown, real, notes: true } });
    }
    if inside_data(&real, reach) {
        return Ok(Located::ReadOnly { shown, real, notes: false });
    }
    // (the names missing are the file's and its folders': the folders are one fewer)
    Ok(Located::File { shown, real, missing: missing.saturating_sub(1) })
}

/// Two real paths are one file (case folded where the reach folds it).
pub fn same_file(a: &str, b: &str, reach: &dyn FileReach) -> bool {
    if reach.fold_case() {
        a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

// ---- reading ----

/// A folder of one's own made (mode 0700 where modes exist): Grimacs's init folder at its first file's save.
pub fn mkdir_private(p: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(p)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(p)
    }
}

/// Whether something is at `p` (a link counts as itself, followed or not).
pub fn exists(p: &str) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// Whether `p` is a folder, a link to one counting (Emacs's file-directory-p).
pub fn is_dir(p: &str) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_dir())
}

/// At most this many entries of a folder are read (dread's DREAD_LIST_MAX).
pub const LIST_MAX: usize = 2000;

/// A file's stamp: its size, its modification time in ns, and on Unix its inode (0 elsewhere); all zero when it is
/// not there. Links are not followed: the real path has none.
pub fn stamp(real: &str) -> (u64, i128, u64) {
    match std::fs::symlink_metadata(real) {
        Ok(m) => stamp_of_meta(&m),
        Err(_) => (0, 0, 0),
    }
}

fn stamp_of_meta(m: &std::fs::Metadata) -> (u64, i128, u64) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (m.size(), m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128, m.ino())
    }
    #[cfg(not(unix))]
    {
        let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i128);
        (m.len(), t, 0)
    }
}

/// A folder's entries, at most LIST_MAX, as (name, whether it is a folder; a link to a folder is one): names that
/// are not UTF-8 left out. None when it cannot be read.
pub fn list_dir(dir: &str) -> Option<Vec<(String, bool)>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).ok()?.take(LIST_MAX) {
        let Ok(e) = e else { continue };
        let Ok(name) = e.file_name().into_string() else { continue };
        let is_dir = std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir());
        out.push((name, is_dir));
    }
    Some(out)
}

/// Why a computer file opens read only, or that it is new (docs/GRIMACS.md 2.11, the checks in order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenNote {
    #[default]
    None,
    /// not there: an empty buffer, written at its first save
    New,
    /// not there, and its folder may not be written: read only
    NewDirWriteProtected,
    /// more than one name (hard links): read only
    HardLinks,
    /// another user's: read only
    OtherOwner,
    /// the account may not write it: read only
    WriteProtected,
}

/// Why a computer file does not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenRefused {
    /// a cloud file not on this computer yet (`reach.online_only`)
    OnlineOnly,
    /// a FIFO, a socket, a device, a folder
    NotRegular,
    /// over TEXT_MAX
    TooLarge,
    /// there, and the open or the read failed (permission, the system's privacy rules)
    Unreadable,
    /// a NUL byte in its first 8 KiB
    NotText,
}

/// One entry of a computer folder as dread lists it: its name, whether it is a folder (a link to one is), its size
/// and its modification time (seconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LongEntry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub mtime: i64,
}

/// A computer folder's entries for dread (dired's `-a`: dot names too), at most LIST_MAX: names that are not UTF-8,
/// and links to nothing, left out. None when it cannot be read.
pub fn list_long(dir: &str) -> Option<Vec<LongEntry>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).ok()?.take(LIST_MAX) {
        let Ok(e) = e else { continue };
        let Ok(name) = e.file_name().into_string() else { continue };
        let Ok(m) = std::fs::metadata(e.path()) else { continue };
        let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
        out.push(LongEntry { name, dir: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, mtime });
    }
    Some(out)
}

/// The data folder made canonical (dread's `/` on a computer).
pub fn data_dir_real(reach: &dyn FileReach) -> String {
    data_real(reach)
}

/// A computer file read for a buffer: its bytes (none for a new one), its stamp, and why it is read only (or new).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextFile {
    pub bytes: Vec<u8>,
    pub stamp: (u64, i128, u64),
    pub note: OpenNote,
}

/// Whether the account may write `p` (access(2) on Unix; elsewhere the read-only flag).
fn may_write(p: &str) -> bool {
    #[cfg(unix)]
    {
        let Ok(c) = std::ffi::CString::new(p) else { return false };
        // SAFETY: a NUL-terminated path this function owns; access reads it and keeps nothing.
        unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(p).is_ok_and(|m| !m.permissions().readonly())
    }
}

/// The folder `p` is in (its parent; the root for the root).
pub fn parent_of(p: &str) -> &str {
    match p.rfind('/') {
        Some(0) => "/",
        Some(k) => &p[..k],
        None => p,
    }
}

/// A computer file at `real` (a canonical path, or one whose folders are missing: `missing` of them) read for a
/// buffer, after the checks of docs/GRIMACS.md 2.11 in order: online only; not a regular file; over TEXT_MAX; the
/// open (O_NONBLOCK, O_NOCTTY and O_NOFOLLOW on Unix, then fstat again); a NUL in the first 8 KiB. A file that is
/// there opens read only when it has other names, is another user's or may not be written; one that is not there is
/// new (read only when its folder is there and may not be written).
pub fn open_text(real: &str, missing: usize, reach: &dyn FileReach) -> Result<TextFile, OpenRefused> {
    use crate::textedit::TEXT_MAX;
    if reach.online_only(real) {
        return Err(OpenRefused::OnlineOnly);
    }
    let md = match std::fs::symlink_metadata(real) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let note = if missing == 0 && !may_write(parent_of(real)) { OpenNote::NewDirWriteProtected } else { OpenNote::New };
            return Ok(TextFile { bytes: Vec::new(), stamp: (0, 0, 0), note });
        }
        Err(_) => return Err(OpenRefused::Unreadable),
    };
    if !md.file_type().is_file() {
        return Err(OpenRefused::NotRegular);
    }
    if md.len() > TEXT_MAX as u64 {
        return Err(OpenRefused::TooLarge);
    }
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_NOFOLLOW);
    }
    let f = o.open(real).map_err(|_| OpenRefused::Unreadable)?;
    let md = f.metadata().map_err(|_| OpenRefused::Unreadable)?;
    if !md.file_type().is_file() {
        return Err(OpenRefused::NotRegular);
    }
    if md.len() > TEXT_MAX as u64 {
        return Err(OpenRefused::TooLarge);
    }
    let mut bytes = Vec::new();
    {
        use std::io::Read;
        f.take(TEXT_MAX as u64 + 1).read_to_end(&mut bytes).map_err(|_| OpenRefused::Unreadable)?;
    }
    if bytes.len() > TEXT_MAX {
        return Err(OpenRefused::TooLarge);
    }
    if bytes[..bytes.len().min(8192)].contains(&0) {
        return Err(OpenRefused::NotText);
    }
    let mut note = OpenNote::None;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid has no arguments and cannot fail.
        let me = unsafe { libc::geteuid() };
        if md.nlink() > 1 {
            note = OpenNote::HardLinks;
        } else if md.uid() != me {
            note = OpenNote::OtherOwner;
        }
    }
    if note == OpenNote::None && !may_write(real) {
        note = OpenNote::WriteProtected;
    }
    Ok(TextFile { bytes, stamp: stamp_of_meta(&md), note })
}

/// A computer file's major mode and dialect by its name (Emacs's auto-mode-alist): `.org` Org, `.md` and
/// `.markdown` Markdown, `.el` Emacs-Lisp, `.txt` Text, anything else Fundamental; only Org and Markdown are read
/// as their markup (org-pretty hides nothing in a file it does not know).
pub fn mode_of(name: &str) -> (&'static str, crate::textview::Dialect) {
    use crate::textview::Dialect;
    let lower = name.to_ascii_lowercase();
    let ends = |e: &str| lower.len() > e.len() && lower.ends_with(e);
    if ends(".org") {
        ("Org", Dialect::Org)
    } else if ends(".md") || ends(".markdown") {
        ("Markdown", Dialect::Md)
    } else if ends(".el") {
        ("Emacs-Lisp", Dialect::Fixed)
    } else if ends(".txt") {
        ("Text", Dialect::Fixed)
    } else {
        ("Fundamental", Dialect::Fixed)
    }
}

// ---- writing ----

/// Why a write failed, as the echo says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteErr {
    Denied,
    Full,
    /// the system's words
    Other(String),
}

impl WriteErr {
    pub fn of(e: &std::io::Error) -> WriteErr {
        if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(libc::EROFS) {
            return WriteErr::Denied;
        }
        if e.raw_os_error() == Some(libc::ENOSPC) {
            return WriteErr::Full;
        }
        let t = e.to_string();
        // (the system's words without Rust's " (os error N)")
        let t = match t.find(" (os error ") {
            Some(k) => t[..k].to_string(),
            None => t,
        };
        WriteErr::Other(t)
    }
}

/// A temporary file made beside `real` for a write: `<folder>/.<name>.grimacs-<pid>-<n>`, made with create_new
/// (O_EXCL: never an existing name, never Emacs's `.#name`), mode 0600 on Unix (`private`) or as a new file's mode
/// (0666 less the umask) when it is a new file's; up to 16 tries. Its path, the file, and its device and inode.
pub fn tmp_beside(real: &str, private: bool) -> std::io::Result<(String, std::fs::File, (u64, u64))> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = parent_of(real);
    let name = &real[real.rfind('/').map_or(0, |k| k + 1)..];
    let mut last = std::io::Error::from(std::io::ErrorKind::AlreadyExists);
    for _ in 0..16 {
        let n = N.fetch_add(1, Ordering::Relaxed);
        let tmp = format!("{}/.{name}.grimacs-{}-{n}", dir.trim_end_matches('/'), std::process::id());
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(if private { 0o600 } else { 0o666 });
        }
        #[cfg(not(unix))]
        let _ = private;
        match o.open(&tmp) {
            Ok(f) => match f.metadata() {
                Ok(m) => return Ok((tmp, f, file_id(&m))),
                Err(e) => {
                    drop(f);
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// A file's device and inode (0, 0 off Unix).
fn file_id(m: &std::fs::Metadata) -> (u64, u64) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (m.dev(), m.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = m;
        (0, 0)
    }
}

/// The temporary removed while it is still the one made (same device and inode).
fn tmp_drop(tmp: &str, id: (u64, u64)) {
    if std::fs::symlink_metadata(tmp).is_ok_and(|m| m.file_type().is_file() && file_id(&m) == id) {
        let _ = std::fs::remove_file(tmp);
    }
}

/// `bytes` put at `real` in one step (docs/GRIMACS.md 2.11, a save's steps 5 to 9): a temporary beside it
/// (tmp_beside), written whole and synced; the permission bits `mode` (the original's, `& 0o777`; None: a new file's,
/// 0666 less the umask) set on it, a refused chmod logged and let go; `reach.keep_metadata` when `real` is there;
/// `reach.replace` (rename onto the real path: a link to it stays a link); the folder synced. On any failure the
/// temporary is removed and `real` is as it was. On Unix the temporary takes the file's group when it has another;
/// when the account cannot give it that group, the bytes are written into the file itself instead (Emacs's
/// backup-by-copying-when-mismatch), so a file shared through its group keeps it. Inside Grimoire's data folder it
/// writes only in Grimacs's own `grimacs` folder (a backup kept there); anywhere else there it is refused, as
/// permission denied.
pub fn write_beside(real: &str, bytes: &[u8], mode: Option<u32>, reach: &dyn FileReach) -> std::io::Result<()> {
    use std::io::Write;
    let dir = reach.canonical(parent_of(real)).unwrap_or_else(|| parent_of(real).to_string());
    if inside_data(&dir, reach) && strip_folder(&dir, &format!("{}/grimacs", data_real(reach)), reach.fold_case()).is_none() {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let (tmp, mut f, id) = tmp_beside(real, mode.is_some())?;
    #[cfg(unix)]
    if let Some(gid) = group_to_keep(real, &f) {
        use std::os::unix::io::AsRawFd;
        // SAFETY: the descriptor is open for the call; an owner of -1 leaves the owner as it is.
        if unsafe { libc::fchown(f.as_raw_fd(), libc::uid_t::MAX, gid) } != 0 {
            drop(f);
            tmp_drop(&tmp, id);
            return write_in_place(real, bytes);
        }
    }
    let fail = |e: std::io::Error| {
        tmp_drop(&tmp, id);
        e
    };
    f.write_all(bytes).map_err(fail)?;
    f.sync_all().map_err(fail)?;
    drop(f);
    #[cfg(unix)]
    if let Some(m) = mode {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(m & 0o777)) {
            crate::qlog!("grimacs: chmod %s: %s", &tmp, &e.to_string());
        }
    }
    #[cfg(not(unix))]
    let _ = mode;
    if std::fs::symlink_metadata(real).is_ok() {
        reach.keep_metadata(real, &tmp);
    }
    reach.replace(&tmp, real).map_err(fail)?;
    if let Ok(d) = std::fs::File::open(parent_of(real)) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// The group the file at `real` has, when the temporary `f` beside it has another (None: no file there yet).
#[cfg(unix)]
fn group_to_keep(real: &str, f: &std::fs::File) -> Option<libc::gid_t> {
    use std::os::unix::fs::MetadataExt;
    let want = std::fs::metadata(real).ok()?.gid();
    (f.metadata().ok()?.gid() != want).then_some(want)
}

/// `bytes` written into the file at `real` itself (truncated, written whole, synced): for a file whose group a new
/// file beside it cannot have.
#[cfg(unix)]
fn write_in_place(real: &str, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).truncate(true).custom_flags(libc::O_NOFOLLOW | libc::O_NOCTTY).open(real)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// The permission bits of the file at `real` (`& 0o777`), None when it is not there (or off Unix).
pub fn mode_bits(real: &str) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::symlink_metadata(real).ok().map(|m| m.permissions().mode() & 0o777)
    }
    #[cfg(not(unix))]
    {
        let _ = real;
        None
    }
}

/// The folders of `real`'s path that are missing made one at a time (at most 8 new levels): each name `name_ok`,
/// each create_dir, then each checked to be a folder. The first folder that could not be made, on failure.
pub fn mkdirs(dir: &str, reach: &dyn FileReach) -> Result<(), String> {
    let (root, rest) = reach.split_root(dir).ok_or_else(|| dir.to_string())?;
    let names: Vec<&str> = rest.split('/').filter(|n| !n.is_empty()).collect();
    let mut made = 0;
    for k in 0..names.len() {
        let at = joined(root, &names[..=k]);
        match std::fs::metadata(&at) {
            Ok(m) if m.is_dir() => continue,
            Ok(_) => return Err(at),
            Err(_) => {}
        }
        if made >= 8 || !reach.name_ok(names[k]) {
            return Err(at);
        }
        let _ = std::fs::create_dir(&at);
        if !std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_dir()) {
            return Err(at);
        }
        made += 1;
    }
    Ok(())
}

/// Whether a backup `name~` may be written where `bak` is: not there, or a regular file of this user's with one name
/// (never a folder, a link, a hard-linked file or another user's).
pub fn backup_ok(bak: &str) -> bool {
    match std::fs::symlink_metadata(bak) {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(m) => {
            if !m.file_type().is_file() {
                return false;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                // SAFETY: geteuid has no arguments and cannot fail.
                m.nlink() == 1 && m.uid() == unsafe { libc::geteuid() }
            }
            #[cfg(not(unix))]
            true
        }
    }
}

/// A path written as one name, Emacs's way for a folder of auto-saves and backups: `!` doubled, `/` made `!`
/// (`/Users/me/plan.txt` is `!Users!me!plan.txt`), and a drive's `:` (`C:/...`) made `!` too. Any other `:` stays,
/// so `a:b` and `a/b` never share a name.
pub fn encode_path(real: &str) -> String {
    let drive = real.as_bytes().get(1) == Some(&b':') && real.as_bytes()[0].is_ascii_alphabetic();
    let mut out = String::with_capacity(real.len() + 8);
    for (k, c) in real.char_indices() {
        match c {
            '!' => out.push_str("!!"),
            '/' => out.push('!'),
            ':' if drive && k == 1 => out.push('!'),
            c => out.push(c),
        }
    }
    out
}

/// The largest file a backup copies (a file grown past it since it was opened keeps no backup).
pub const BACKUP_MAX: usize = 64 << 20;

/// A computer file's backup (Emacs's make-backup-files): `name~` beside it; with backup-directory-alist naming a
/// folder `dir`, `dir/<encoded>~` (encode_path).
pub fn backup_path(real: &str, dir: Option<&str>) -> String {
    match dir {
        Some(d) => format!("{}/{}~", d.trim_end_matches('/'), encode_path(real)),
        None => format!("{real}~"),
    }
}

/// FNV-1a, 64 bits.
fn fnv1a(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// A computer file's auto-save copy (docs/GRIMACS.md 2.11): `<data>/grimacs/auto-save/#<encoded>#`, its real path
/// encoded (encode_path); a name over 200 bytes keeps the last 150 bytes of it and a 16-hex FNV-1a of the whole real
/// path.
pub fn autosave_path(real: &str) -> String {
    let mut name = encode_path(real);
    if name.len() + 2 > 200 {
        let mut k = name.len() - 150;
        while !name.is_char_boundary(k) {
            k += 1;
        }
        name = format!("{}{:016x}", &name[k..], fnv1a(real.as_bytes()));
    }
    format!("{}/#{name}#", autosave_dir())
}

/// Grimacs's folder of auto-save copies in the data folder.
pub fn autosave_dir() -> String {
    format!("{}/grimacs/auto-save", crate::store::store_root().trim_end_matches('/'))
}

/// The auto-save copy of `real` written (mode 0600), its folders made first (real folders, never through a link).
pub fn autosave_write(real: &str, bytes: &[u8]) -> std::io::Result<()> {
    let root = crate::store::store_root();
    let mut p = root.trim_end_matches('/').to_string();
    for d in ["grimacs", "auto-save"] {
        p.push('/');
        p.push_str(d);
        if std::fs::symlink_metadata(&p).is_err() {
            let _ = std::fs::create_dir(&p);
        }
        if !std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_dir()) {
            return Err(std::io::ErrorKind::NotADirectory.into());
        }
    }
    write_beside_plain(&autosave_path(real), bytes)
}

/// write_beside for Grimacs's own files (auto-save copies, mode 0600): a plain rename inside the data folder.
fn write_beside_plain(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let (tmp, mut f, id) = tmp_beside(path, true)?;
    let fail = |e: std::io::Error| {
        tmp_drop(&tmp, id);
        e
    };
    f.write_all(bytes).map_err(fail)?;
    f.sync_all().map_err(fail)?;
    drop(f);
    std::fs::rename(&tmp, path).map_err(fail)
}

/// The auto-save copy of `real` taken away (after a save, or a kill of a clean buffer).
pub fn autosave_remove(real: &str) {
    let p = autosave_path(real);
    if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file()) {
        let _ = std::fs::remove_file(&p);
    }
}

/// Emacs's lock beside `real` (`.#name`, a link to `user@host.pid:boot`), when another Emacs holds the file: its
/// owner's part (`user@host`).
pub fn lock_owner(real: &str) -> Option<String> {
    let k = real.rfind('/')?;
    let lock = format!("{}/.#{}", &real[..k], &real[k + 1..]);
    let t = std::fs::read_link(&lock).ok()?.into_os_string().into_string().ok()?;
    let t = t.split(':').next().unwrap_or(&t);
    let who = t.rsplit_once('.').map_or(t, |(w, _)| w);
    (!who.is_empty()).then(|| who.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A reach over a scratch folder: its home, never the real one; `fold` folds case.
    pub(crate) struct TestReach {
        pub home: String,
        pub fold: bool,
    }
    impl FileReach for TestReach {
        fn home(&self) -> &str {
            &self.home
        }
        fn fold_case(&self) -> bool {
            self.fold
        }
    }

    /// A scratch folder of the test's own under GRIMOIRE_TEST_TMP (else the system's temporary folder), made
    /// canonical, empty.
    pub(crate) fn scratch(tag: &str) -> String {
        let base = std::env::var("GRIMOIRE_TEST_TMP").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let d = base.join(format!("gfile-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::canonicalize(&d).unwrap().into_os_string().into_string().unwrap()
    }

    /// A reach with its home at `home`, leaked for the 'static the platform hands out.
    pub(crate) fn reach_at(home: &str, fold: bool) -> &'static TestReach {
        Box::leak(Box::new(TestReach { home: home.to_string(), fold }))
    }

    #[test]
    fn expand_folds_and_restarts() {
        let r = TestReach { home: "/home/me".into(), fold: false };
        let e = |t: &str| expand(t, "/home/me/docs", &r);
        assert_eq!(e("~"), Ok("/home/me".into()));
        assert_eq!(e("~/"), Ok("/home/me".into()));
        assert_eq!(e("~/x.txt"), Ok("/home/me/x.txt".into()));
        assert_eq!(e("x.txt"), Ok("/home/me/docs/x.txt".into()));
        assert_eq!(e("./a/../b/x.txt"), Ok("/home/me/docs/b/x.txt".into()));
        assert_eq!(e("../x.txt"), Ok("/home/me/x.txt".into()));
        assert_eq!(e("/etc/hosts"), Ok("/etc/hosts".into()));
        assert_eq!(e("/.."), Ok("/".into()));
        assert_eq!(e("/../../x"), Ok("/x".into()));
        assert_eq!(e("/"), Ok("/".into()));
        assert_eq!(e("a//etc/hosts"), Ok("/etc/hosts".into()));
        assert_eq!(e("/usr/~/x"), Ok("/home/me/x".into()));
        assert_eq!(e("/usr/~"), Ok("/home/me".into()));
        assert_eq!(e("~/a/~/b"), Ok("/home/me/b".into()));
        assert_eq!(e("$HOME/x"), Ok("/home/me/docs/$HOME/x".into()));
        assert_eq!(e("~root/x"), Err(Refusal::OtherUser("root".into())));
        assert_eq!(e("a\u{7}b"), Err(Refusal::BadPath));
        assert_eq!(e(&format!("{}.txt", "y".repeat(252))), Err(Refusal::BadPath));
        let deep = vec!["d"; 31].join("/");
        assert_eq!(e(&format!("/{deep}/x")).map(|p| p.len()), Ok(64));
        assert_eq!(e(&format!("/{deep}/x/y")), Err(Refusal::BadPath));
        let long = vec!["n".repeat(200); 5].join("/");
        assert!(e(&format!("/{long}")).is_ok());
        assert_eq!(e(&format!("/{long}/{}", "n".repeat(30))), Err(Refusal::BadPath));
        // (the restart and the shadow's length)
        assert_eq!(restart_at("~/docs//etc", &r), 7);
        assert_eq!(restart_at("~/docs/~/x", &r), 7);
        assert_eq!(restart_at("~/docs/x", &r), 0);
        assert_eq!(restart_at("/a/b", &r), 0);
    }

    #[test]
    fn abbreviate_writes_home_as_a_tilde() {
        let r = TestReach { home: "/home/me".into(), fold: false };
        assert_eq!(abbreviate("/home/me", &r), "~");
        assert_eq!(abbreviate("/home/me/x.txt", &r), "~/x.txt");
        assert_eq!(abbreviate("/home/meadow/x", &r), "/home/meadow/x");
        assert_eq!(abbreviate("/HOME/me/x", &r), "/HOME/me/x");
        let f = TestReach { home: "/Users/Me".into(), fold: true };
        assert_eq!(abbreviate("/users/me/x", &f), "~/x");
        assert_eq!(strip_folder("/a/b", "/", false), Some("a/b"));
        assert_eq!(strip_folder("/a", "/a", false), Some(""));
        assert_eq!(strip_folder("/ab", "/a", false), None);
    }

    /// locate over a scratch home whose data folder is `grimoire` in it: Notes' notes, Grimoire's own files, the
    /// computer's files, folders, new files under missing folders, links and folded case.
    #[test]
    fn locate_finds_each_kind_of_place() {
        let home = scratch("locate");
        let data = format!("{home}/grimoire");
        assert_eq!(crate::store::store_init(&data), 0);
        std::fs::create_dir_all(format!("{data}/notes/sub")).unwrap();
        std::fs::write(format!("{data}/notes/a.org"), "x").unwrap();
        std::fs::write(format!("{data}/notes/.x.org"), "x").unwrap();
        std::fs::write(format!("{data}/notes/b.txt"), "x").unwrap();
        std::fs::write(format!("{data}/grimacs.ini"), "x").unwrap();
        std::fs::create_dir_all(format!("{home}/docs")).unwrap();
        std::fs::write(format!("{home}/docs/plan.txt"), "x").unwrap();
        let r = TestReach { home: home.clone(), fold: false };
        let l = |t: &str| locate(t, &home, &r);
        assert_eq!(l("~/grimoire/notes/a.org"), Ok(Located::Note("a.org".into())));
        assert_eq!(l("grimoire/notes/sub/new.md"), Ok(Located::Note("sub/new.md".into())));
        assert_eq!(l("~/grimoire/notes/ideas/2026/x.org"), Ok(Located::Note("ideas/2026/x.org".into())));
        assert!(matches!(l("~/grimoire/notes/.x.org"), Ok(Located::ReadOnly { notes: true, .. })));
        assert!(matches!(l("~/grimoire/notes/b.txt"), Ok(Located::ReadOnly { notes: true, .. })));
        let ini = l("~/grimoire/grimacs.ini");
        assert_eq!(ini, Ok(Located::ReadOnly { shown: "~/grimoire/grimacs.ini".into(), real: format!("{data}/grimacs.ini"), notes: false }));
        assert_eq!(l("~/docs/plan.txt"), Ok(Located::File { shown: "~/docs/plan.txt".into(), real: format!("{home}/docs/plan.txt"), missing: 0 }));
        assert_eq!(l("~/docs/new/deeper/n.txt"), Ok(Located::File { shown: "~/docs/new/deeper/n.txt".into(), real: format!("{home}/docs/new/deeper/n.txt"), missing: 2 }));
        assert_eq!(l("~/docs"), Ok(Located::Folder { shown: "~/docs".into(), real: format!("{home}/docs") }));
        assert_eq!(l("~/docs/plan.txt/x"), Err(Refusal::BadPath), "a file where a folder is needed");
        assert!(inside_data(&format!("{data}/notes/a.org"), &r) && !inside_data(&format!("{home}/docs"), &r));
        #[cfg(unix)]
        {
            // a home link into Notes gives the note; a link to a file gives its target; a link to nothing, nothing
            std::os::unix::fs::symlink(format!("{data}/notes"), format!("{home}/Notes")).unwrap();
            assert_eq!(l("~/Notes/a.org"), Ok(Located::Note("a.org".into())));
            std::os::unix::fs::symlink(format!("{home}/docs/plan.txt"), format!("{home}/plan-link")).unwrap();
            assert_eq!(l("~/plan-link"), Ok(Located::File { shown: "~/plan-link".into(), real: format!("{home}/docs/plan.txt"), missing: 0 }));
            std::os::unix::fs::symlink(format!("{home}/gone"), format!("{home}/dangling")).unwrap();
            assert_eq!(l("~/dangling"), Err(Refusal::BadPath));
        }
        let f = TestReach { home: home.clone(), fold: true };
        assert!(same_file("/A/b", "/a/B", &f) && !same_file("/A/b", "/a/B", &r));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A reach whose online-only file is `cloud.txt`.
    struct CloudReach(String);
    impl FileReach for CloudReach {
        fn home(&self) -> &str {
            &self.0
        }
        fn online_only(&self, real: &str) -> bool {
            real.ends_with("/cloud.txt")
        }
    }

    /// open_text's checks in order: online only, not a regular file (a FIFO is never opened), over TEXT_MAX, a NUL;
    /// read only for a file that may not be written, a hard link; new files, with a folder that may not be written.
    #[test]
    fn open_text_checks_in_order() {
        let home = scratch("open");
        let r = CloudReach(home.clone());
        let at = |n: &str| format!("{home}/{n}");
        std::fs::write(at("plain.txt"), "hello\n").unwrap();
        let got = open_text(&at("plain.txt"), 0, &r).unwrap();
        assert_eq!((got.bytes.as_slice(), got.note), (&b"hello\n"[..], OpenNote::None));
        assert_eq!(got.stamp, stamp(&at("plain.txt")));
        std::fs::write(at("cloud.txt"), "x").unwrap();
        assert_eq!(open_text(&at("cloud.txt"), 0, &r), Err(OpenRefused::OnlineOnly));
        std::fs::write(at("nul.txt"), b"a\0b").unwrap();
        assert_eq!(open_text(&at("nul.txt"), 0, &r), Err(OpenRefused::NotText));
        std::fs::write(at("big.txt"), vec![b'x'; crate::textedit::TEXT_MAX + 1]).unwrap();
        assert_eq!(open_text(&at("big.txt"), 0, &r), Err(OpenRefused::TooLarge));
        std::fs::create_dir(at("dir")).unwrap();
        assert_eq!(open_text(&at("dir"), 0, &r), Err(OpenRefused::NotRegular));
        assert_eq!(open_text(&at("new.txt"), 0, &r).map(|t| t.note), Ok(OpenNote::New));
        assert_eq!(open_text(&at("a/b/new.txt"), 2, &r).map(|t| t.note), Ok(OpenNote::New));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let fifo = std::ffi::CString::new(at("fifo")).unwrap();
            // SAFETY: a NUL-terminated path the test owns.
            assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
            assert_eq!(open_text(&at("fifo"), 0, &r), Err(OpenRefused::NotRegular));
            std::fs::hard_link(at("plain.txt"), at("twin.txt")).unwrap();
            assert_eq!(open_text(&at("plain.txt"), 0, &r).map(|t| t.note), Ok(OpenNote::HardLinks));
            std::fs::write(at("ro.txt"), "x").unwrap();
            std::fs::set_permissions(at("ro.txt"), std::fs::Permissions::from_mode(0o444)).unwrap();
            // SAFETY: getuid has no arguments and cannot fail.
            let root = unsafe { libc::geteuid() } == 0;
            if !root {
                assert_eq!(open_text(&at("ro.txt"), 0, &r).map(|t| t.note), Ok(OpenNote::WriteProtected));
                std::fs::set_permissions(at("dir"), std::fs::Permissions::from_mode(0o555)).unwrap();
                assert_eq!(open_text(&at("dir/new.txt"), 0, &r).map(|t| t.note), Ok(OpenNote::NewDirWriteProtected));
                std::fs::set_permissions(at("dir"), std::fs::Permissions::from_mode(0o755)).unwrap();
                std::fs::write(at("secret.txt"), "x").unwrap();
                std::fs::set_permissions(at("secret.txt"), std::fs::Permissions::from_mode(0o000)).unwrap();
                assert_eq!(open_text(&at("secret.txt"), 0, &r), Err(OpenRefused::Unreadable));
            }
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// write_beside keeps the permission bits (0600, 0755), writes a link's target (the link stays one), never
    /// touches a neighbour (`x.txt.tmp`, a `.x.txt.grimacs-*` there already), leaves no temporary; refused, it leaves
    /// the file byte for byte.
    #[test]
    fn write_beside_changes_the_bytes_only() {
        let home = scratch("write");
        let r = TestReach { home: home.clone(), fold: false };
        let at = |n: &str| format!("{home}/{n}");
        assert_eq!(crate::store::store_init(&at("grimoire")), 0);
        // inside the data folder: only Grimacs's own folder takes a write
        std::fs::create_dir_all(at("grimoire/notes")).unwrap();
        std::fs::create_dir_all(at("grimoire/grimacs")).unwrap();
        for refused in ["grimoire/settings.ini", "grimoire/notes/x.org", "grimoire/notes/x.org~"] {
            let e = write_beside(&at(refused), b"x", None, &r).unwrap_err();
            assert_eq!(WriteErr::of(&e), WriteErr::Denied, "{refused}");
            assert!(std::fs::symlink_metadata(at(refused)).is_err(), "{refused}");
        }
        write_beside(&at("grimoire/grimacs/!home!x.txt~"), b"kept", None, &r).unwrap();
        std::fs::write(at("x.txt"), "old\n").unwrap();
        std::fs::write(at("x.txt.tmp"), "neighbour").unwrap();
        let planted = at(&format!(".x.txt.grimacs-{}-0", std::process::id()));
        std::fs::write(&planted, "other").unwrap();
        write_beside(&at("x.txt"), b"new\n", mode_bits(&at("x.txt")), &r).unwrap();
        assert_eq!(std::fs::read(at("x.txt")).unwrap(), b"new\n");
        assert_eq!(std::fs::read(at("x.txt.tmp")).unwrap(), b"neighbour");
        assert_eq!(std::fs::read(&planted).unwrap(), b"other");
        let temps = |home: &str| std::fs::read_dir(home).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".x.txt.grimacs-")).count();
        assert_eq!(temps(&home), 1, "only the one planted");
        // a new file: written whole
        write_beside(&at("n.txt"), b"n", None, &r).unwrap();
        assert_eq!(std::fs::read(at("n.txt")).unwrap(), b"n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for m in [0o600, 0o755] {
                std::fs::set_permissions(at("x.txt"), std::fs::Permissions::from_mode(m)).unwrap();
                write_beside(&at("x.txt"), b"m\n", mode_bits(&at("x.txt")), &r).unwrap();
                assert_eq!(mode_bits(&at("x.txt")), Some(m));
            }
            std::os::unix::fs::symlink(at("x.txt"), at("link.txt")).unwrap();
            let (real, _) = real_of(&at("link.txt"), &r).unwrap();
            write_beside(&real, b"through\n", mode_bits(&real), &r).unwrap();
            assert!(std::fs::symlink_metadata(at("link.txt")).unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read(at("link.txt")).unwrap(), b"through\n");
            // a file of another of the account's groups keeps that group (Linux gives a new file the saver's group,
            // a Mac the folder's)
            {
                use std::os::unix::fs::MetadataExt;
                // SAFETY: getgroups with a 64-entry buffer writes at most 64 ids.
                let mut gs = [0 as libc::gid_t; 64];
                let n = unsafe { libc::getgroups(64, gs.as_mut_ptr()) }.max(0) as usize;
                let have = std::fs::metadata(at("x.txt")).unwrap().gid();
                if let Some(&g) = gs[..n].iter().find(|&&g| g != have) {
                    let c = std::ffi::CString::new(at("x.txt")).unwrap();
                    // SAFETY: a valid NUL-terminated path; an owner of -1 leaves the owner as it is.
                    if unsafe { libc::chown(c.as_ptr(), libc::uid_t::MAX, g) } == 0 {
                        write_beside(&at("x.txt"), b"group\n", mode_bits(&at("x.txt")), &r).unwrap();
                        assert_eq!(std::fs::metadata(at("x.txt")).unwrap().gid(), g);
                        assert_eq!(std::fs::read(at("x.txt")).unwrap(), b"group\n");
                        assert_eq!(mode_bits(&at("x.txt")), Some(0o755));
                    }
                }
            }
            // SAFETY: geteuid has no arguments and cannot fail.
            if unsafe { libc::geteuid() } != 0 {
                std::fs::create_dir(at("ro")).unwrap();
                std::fs::write(at("ro/y.txt"), "kept\n").unwrap();
                std::fs::set_permissions(at("ro"), std::fs::Permissions::from_mode(0o555)).unwrap();
                let e = write_beside(&at("ro/y.txt"), b"lost", mode_bits(&at("ro/y.txt")), &r).unwrap_err();
                assert_eq!(WriteErr::of(&e), WriteErr::Denied);
                assert_eq!(std::fs::read(at("ro/y.txt")).unwrap(), b"kept\n");
                std::fs::set_permissions(at("ro"), std::fs::Permissions::from_mode(0o755)).unwrap();
                assert_eq!(std::fs::read_dir(at("ro")).unwrap().count(), 1, "no temporary left");
            }
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The names of backups and auto-save copies: `name~` beside the file or in backup-directory-alist's folder,
    /// Emacs's `!` encoding, long names cut and hashed; backup_ok takes a new name or the account's own plain file.
    #[test]
    fn backup_and_auto_save_names() {
        assert_eq!(backup_path("/home/me/plan.txt", None), "/home/me/plan.txt~");
        assert_eq!(backup_path("/home/me/plan.txt", Some("/home/me/.bak/")), "/home/me/.bak/!home!me!plan.txt~");
        assert_eq!(encode_path("/a!b/c:d"), "!a!!b!c:d");
        assert_eq!(encode_path("C:/Users/me"), "C!!Users!me");
        // (a `:` in a name and a folder's `/` never share a copy)
        assert_ne!(encode_path("/x/notes 10:30.txt"), encode_path("/x/notes 10/30.txt"));
        assert_ne!(autosave_path("/x/notes 10:30.txt"), autosave_path("/x/notes 10/30.txt"));
        let home = scratch("names");
        assert_eq!(crate::store::store_init(&format!("{home}/grimoire")), 0);
        let dir = autosave_dir();
        assert_eq!(dir, format!("{home}/grimoire/grimacs/auto-save"));
        assert_eq!(autosave_path("/Users/me/Documents/plan.txt"), format!("{dir}/#!Users!me!Documents!plan.txt#"));
        let long = format!("/{}/x.txt", "d".repeat(300));
        let name = autosave_path(&long)[dir.len() + 1..].to_string();
        assert!(name.len() <= 200 && name.starts_with('#') && name.ends_with('#'), "{name}");
        assert!(name.contains("x.txt") && name.ends_with(&format!("{:016x}#", fnv1a(long.as_bytes()))), "{name}");
        assert_ne!(autosave_path(&long), autosave_path(&format!("/e{}", &long[2..])));
        // the copy written (its folders made) and taken away
        autosave_write("/Users/me/plan.txt", b"edits").unwrap();
        assert_eq!(std::fs::read(autosave_path("/Users/me/plan.txt")).unwrap(), b"edits");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(autosave_path("/Users/me/plan.txt")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        autosave_remove("/Users/me/plan.txt");
        assert!(std::fs::symlink_metadata(autosave_path("/Users/me/plan.txt")).is_err());
        let at = |n: &str| format!("{home}/{n}");
        assert!(backup_ok(&at("new~")));
        std::fs::write(at("old~"), "x").unwrap();
        assert!(backup_ok(&at("old~")));
        std::fs::create_dir(at("dir~")).unwrap();
        assert!(!backup_ok(&at("dir~")));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(at("old~"), at("link~")).unwrap();
            assert!(!backup_ok(&at("link~")));
            std::fs::hard_link(at("old~"), at("twin~")).unwrap();
            assert!(!backup_ok(&at("twin~")));
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// mkdirs makes the missing folders one at a time (at most 8 new), stops at a file in the way; lock_owner reads
    /// Emacs's `.#name` link.
    #[test]
    fn folders_made_and_another_emacs_seen() {
        let home = scratch("mkdirs");
        let r = TestReach { home: home.clone(), fold: false };
        assert_eq!(mkdirs(&format!("{home}/a/b/c"), &r), Ok(()));
        assert!(std::fs::metadata(format!("{home}/a/b/c")).unwrap().is_dir());
        assert_eq!(mkdirs(&format!("{home}/a/b/c"), &r), Ok(()), "there already");
        std::fs::write(format!("{home}/f"), "x").unwrap();
        assert_eq!(mkdirs(&format!("{home}/f/g"), &r), Err(format!("{home}/f")));
        let nine = (1..=9).map(|k| k.to_string()).collect::<Vec<_>>().join("/");
        assert!(mkdirs(&format!("{home}/deep/{nine}"), &r).is_err(), "at most 8 new levels");
        #[cfg(unix)]
        {
            std::fs::write(format!("{home}/plan.txt"), "x").unwrap();
            std::os::unix::fs::symlink("me@host.1234:1700000000", format!("{home}/.#plan.txt")).unwrap();
            assert_eq!(lock_owner(&format!("{home}/plan.txt")), Some("me@host".to_string()));
        }
        assert_eq!(lock_owner(&format!("{home}/f")), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn list_dir_and_modes() {
        let home = scratch("list");
        std::fs::create_dir(format!("{home}/sub")).unwrap();
        std::fs::write(format!("{home}/a.txt"), "").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(format!("{home}/sub"), format!("{home}/sublink")).unwrap();
        let mut l = list_dir(&home).unwrap();
        l.sort();
        let mut want = vec![("a.txt".to_string(), false), ("sub".to_string(), true)];
        #[cfg(unix)]
        want.push(("sublink".to_string(), true));
        assert_eq!(l, want);
        assert_eq!(list_dir(&format!("{home}/a.txt")), None);
        use crate::textview::Dialect;
        assert_eq!(mode_of("x.ORG"), ("Org", Dialect::Org));
        assert_eq!(mode_of("r.markdown"), ("Markdown", Dialect::Md));
        assert_eq!(mode_of("init.el"), ("Emacs-Lisp", Dialect::Fixed));
        assert_eq!(mode_of("plan.txt"), ("Text", Dialect::Fixed));
        assert_eq!(mode_of("Makefile"), ("Fundamental", Dialect::Fixed));
        assert_eq!(mode_of(".org"), ("Fundamental", Dialect::Fixed));
        assert_eq!(parent_of("/a/b"), "/a");
        assert_eq!(parent_of("/a"), "/");
        let _ = std::fs::remove_dir_all(&home);
    }
}
