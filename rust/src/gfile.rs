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
}
