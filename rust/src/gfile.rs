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
