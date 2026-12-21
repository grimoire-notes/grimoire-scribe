//! Grimacs's file prompt on a computer, its pure parts (Rust only, Grimacs, issue #544; docs/GRIMACS.md 2.11): what
//! the input says, the rows a folder's listing gives for it, their order and which line is selected, as plain
//! Vertico has them (vertico.el's vertico--recompute, vertico-sort-history-length-alpha, vertico-preselect
//! 'directory). The listing itself is gfile.rs's; the keys are grimacsmini.rs's.

use crate::gfile::{restart_at, FileReach};

/// The input's parts: how many bytes before a restart are the shadow (drawn gray, ignored), the folder part (up to
/// and with the last `/` after the shadow) and the name part (after it).
pub fn parse_input<'a>(input: &'a str, reach: &dyn FileReach) -> (usize, &'a str, &'a str) {
    let shadow = restart_at(input, reach);
    let live = &input[shadow..];
    match live.rfind('/') {
        Some(k) => (shadow, &live[..=k], &live[k + 1..]),
        None => (shadow, "", live),
    }
}

/// Whether `name` starts with `prefix` (Emacs's basic completion style), case folded with `fold`.
fn starts(name: &str, prefix: &str, fold: bool) -> bool {
    if fold {
        name.to_lowercase().starts_with(&prefix.to_lowercase())
    } else {
        name.starts_with(prefix)
    }
}

/// A name completion leaves out while anything else matches (Emacs's completion-ignored-extensions as Vertico
/// applies them): a backup `name~`, and the folders `.git/`, `.svn/`, `.hg/`.
fn ignored(row: &str) -> bool {
    row.ends_with('~') || matches!(row, ".git/" | ".svn/" | ".hg/")
}

/// The rows for a name part: the listing's entries (name, is folder; a folder's row ends in `/`) whose name starts
/// with it, ignored names left out unless nothing else matches; ordered by `hist` (names in the folder from
/// file-name-history, most recent first), then by length, then alphabetically; then `name/` (the name part naming a
/// folder without its slash) and the name part itself, when they are rows, moved to the front, the typed name
/// first.
pub fn rows(listing: &[(String, bool)], name_part: &str, fold: bool, hist: &[String]) -> Vec<String> {
    let all: Vec<String> = listing.iter().filter(|(n, _)| starts(n, name_part, fold)).map(|(n, d)| if *d { format!("{n}/") } else { n.clone() }).collect();
    let kept: Vec<String> = all.iter().filter(|r| !ignored(r)).cloned().collect();
    let mut out = if kept.is_empty() { all } else { kept };
    let rank = |r: &String| hist.iter().position(|h| if fold { h.to_lowercase() == r.to_lowercase() } else { h == r }).unwrap_or(usize::MAX);
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.chars().count().cmp(&b.chars().count())).then(a.cmp(b)));
    if !name_part.is_empty() {
        for front in [format!("{name_part}/"), name_part.to_string()] {
            if let Some(k) = out.iter().position(|r| *r == front) {
                let r = out.remove(k);
                out.insert(0, r);
            }
        }
    }
    out
}

/// The names in a folder that file-name-history holds, most recent first: each entry (an absolute path, `folder`
/// absolute without a trailing `/`) inside `folder` gives its next name, `name/` when more follows.
pub fn hist_names(hist_abs: &[String], folder: &str, fold: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for h in hist_abs {
        let Some(rest) = crate::gfile::strip_folder(h, folder, fold) else { continue };
        if rest.is_empty() {
            continue;
        }
        let name = match rest.split_once('/') {
            Some((n, _)) => format!("{n}/"),
            None => rest.to_string(),
        };
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// vertico-preselect 'directory: the prompt line is selected (not a row) when there are no rows, or when the name
/// part is empty and the folder part names a folder that is there.
pub fn preselect_prompt(no_rows: bool, name_part_empty: bool, folder_there: bool) -> bool {
    no_rows || (name_part_empty && folder_there)
}

/// M-DEL in a file prompt: the input up to the `/` before its last name (a name typed, or a folder's `name/`), so a
/// folder's path climbs one folder; "" when there is none.
pub fn climb(input: &str) -> &str {
    let t = input.strip_suffix('/').unwrap_or(input);
    match t.rfind('/') {
        Some(k) => &input[..=k],
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home;
    impl FileReach for Home {
        fn home(&self) -> &str {
            "/home/me"
        }
    }

    fn listing(names: &[&str]) -> Vec<(String, bool)> {
        names.iter().map(|n| match n.strip_suffix('/') {
            Some(d) => (d.to_string(), true),
            None => (n.to_string(), false),
        }).collect()
    }

    #[test]
    fn the_input_in_parts() {
        assert_eq!(parse_input("~/docs/pl", &Home), (0, "~/docs/", "pl"));
        assert_eq!(parse_input("~/docs/", &Home), (0, "~/docs/", ""));
        assert_eq!(parse_input("pl", &Home), (0, "", "pl"));
        assert_eq!(parse_input("~/docs//etc/ho", &Home), (7, "/etc/", "ho"));
        assert_eq!(parse_input("~/docs/~/x", &Home), (7, "~/", "x"));
    }

    #[test]
    fn rows_match_by_prefix_folded_or_not() {
        let l = listing(&["Documents/", "Downloads/", "docs/", "plan.txt", "Plan.md"]);
        assert_eq!(rows(&l, "Do", false, &[]), ["Documents/", "Downloads/"]);
        assert_eq!(rows(&l, "do", true, &[]), ["docs/", "Documents/", "Downloads/"]);
        assert_eq!(rows(&l, "pl", true, &[]), ["Plan.md", "plan.txt"]);
        assert_eq!(rows(&l, "pl", false, &[]), ["plan.txt"]);
        assert!(rows(&l, "zz", false, &[]).is_empty());
    }

    #[test]
    fn dot_names_are_rows_and_ignored_names_only_when_alone() {
        let l = listing(&[".git/", ".emacs", "a.txt~", "a.txt", ".hg/"]);
        assert_eq!(rows(&l, "", false, &[]), ["a.txt", ".emacs"]);
        assert_eq!(rows(&l, ".", false, &[]), [".emacs"]);
        assert_eq!(rows(&l, ".g", false, &[]), [".git/"]);
        assert_eq!(rows(&l, "a.txt", false, &[]), ["a.txt"]);
        assert_eq!(rows(&l, "a.txt~", false, &[]), ["a.txt~"]);
    }

    #[test]
    fn rows_in_order_history_length_alpha_typed_first() {
        let l = listing(&["bbb", "aa", "c", "ab/", "abc", "ab"]);
        assert_eq!(rows(&l, "", false, &[]), ["c", "aa", "ab", "ab/", "abc", "bbb"]);
        assert_eq!(rows(&l, "", false, &["bbb".into(), "aa".into()]), ["bbb", "aa", "c", "ab", "ab/", "abc"]);
        // (the typed name first, its folder next)
        assert_eq!(rows(&l, "ab", false, &[]), ["ab", "ab/", "abc"]);
        let l = listing(&["abc", "ab/"]);
        assert_eq!(rows(&l, "ab", false, &[]), ["ab/", "abc"]);
    }

    #[test]
    fn history_names_in_a_folder() {
        let h = ["/home/me/docs/plan.txt", "/home/me/x.org", "/home/me/docs/sub/y.md", "/etc/hosts", "/home/me/docs/plan.txt"].map(String::from);
        assert_eq!(hist_names(&h, "/home/me/docs", false), ["plan.txt", "sub/"]);
        assert_eq!(hist_names(&h, "/home/me", false), ["docs/", "x.org"]);
        assert_eq!(hist_names(&h, "/HOME/ME", true), ["docs/", "x.org"]);
    }

    #[test]
    fn the_prompt_is_selected_for_a_folder_and_for_no_rows() {
        assert!(preselect_prompt(true, false, false));
        assert!(preselect_prompt(false, true, true));
        assert!(!preselect_prompt(false, true, false));
        assert!(!preselect_prompt(false, false, true));
    }

    #[test]
    fn m_del_climbs() {
        assert_eq!(climb("~/docs/pl"), "~/docs/");
        assert_eq!(climb("~/docs/"), "~/");
        assert_eq!(climb("~/"), "");
        assert_eq!(climb("/"), "");
        assert_eq!(climb("/etc/"), "/");
        assert_eq!(climb("pl"), "");
    }
}
