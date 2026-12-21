//! Grimacs's guide and quickstart (Rust only, Grimacs, issue #592): docs/GRIMACS-GUIDE.org, built in, shown as the
//! read-only Org buffer `*Grimacs Guide*` by C-h t, M-x grimacs-guide (or help-with-tutorial) and the start screen's
//! last item; `q` goes back.
//!
//! The guide is rolling: each change to Grimacs updates it, and its tests hold it to the code.
//! - Its Packages section lists exactly grimacsinit's PACKAGES.
//! - Every `- KEYS :: NAME, what` line of its key sections is bound to NAME, and NAME is an M-x command.
//! - Every `M-x NAME` it writes is a command.
//! - Every emacs-lisp block of its recipes loads with no error on a reader and with no note on a computer.
//! - What its Not yet in Grimacs section names (`~NAME~`) is no command, package or variable of Grimacs: when one
//!   lands, the test says to move it to New in Grimacs.
//! - New in Grimacs's versions are newest first and none is after the app's; their lines are dated, newest first.

use crate::grimacs::Kind;
use crate::prelude::*;
use crate::textview::Dialect;

/// The guide's text.
pub const GUIDE: &str = include_str!("../../docs/GRIMACS-GUIDE.org");

/// The guide's buffer.
pub const GUIDE_BUFFER: &str = "*Grimacs Guide*";

/// C-h t: the guide, from its start, read-only; `q` goes back to the buffer it was opened from.
pub(crate) fn guide(a: &mut App) {
    crate::grimacscmd::special(a, Kind::Guide, GUIDE_BUFFER, GUIDE, Dialect::Org);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grimacsinit as gi;
    use crate::grimacskeys::{cmd_by_name, cmd_name, lookup, Lookup};

    /// The lines of the guide's top-level section `name` (its `* name` heading's, to the next one).
    fn section(name: &str) -> Vec<&'static str> {
        let head = format!("* {name}");
        let mut lines = GUIDE.lines().skip_while(|l| *l != head);
        assert_eq!(lines.next(), Some(head.as_str()), "no section {head}");
        lines.take_while(|l| !l.starts_with("* ")).collect()
    }

    /// A section's `- A :: B` lines: (A, B).
    fn rows(name: &str) -> Vec<(&'static str, &'static str)> {
        section(name).into_iter().filter_map(|l| l.strip_prefix("- ")?.split_once(" :: ")).collect()
    }

    /// The keys Org's own code takes in an Org buffer (grimacsorg::org_key; the mode keys are MODE_KEYS), as the
    /// guide writes them, with the command each runs.
    const ORG_OWN: &[(&str, &str)] = &[("TAB", "org-cycle"), ("S-TAB", "org-global-cycle"), ("S-<left>", "org-shiftleft"), ("S-<right>", "org-shiftright"), ("S-<up>", "org-priority-up"), ("S-<down>", "org-priority-down")];

    /// Every key the guide's key sections name runs the command its line names (BINDINGS, the leader's, an Org
    /// buffer's mode keys or Org's own keys), and that command is M-x's.
    #[test]
    fn every_key_the_guide_names_runs_the_command_it_names() {
        let mut fails = Vec::new();
        let mut n = 0;
        for sec in ["The first keys", "Notes and links", "Org basics", "With evil mode on"] {
            let rows = rows(sec);
            assert!(rows.len() >= 6, "{sec}: {} key lines", rows.len());
            for (keys, what) in rows {
                n += 1;
                let name = what.split(',').next().unwrap();
                if cmd_by_name(name).is_none() {
                    fails.push(format!("{sec}: {keys}: no command {name}"));
                    continue;
                }
                let runs = match lookup(keys) {
                    Lookup::Cmd(c) => Some(cmd_name(c)),
                    _ => gi::MODE_KEYS.iter().find(|(m, k, _)| *m == gi::Mode::Org && *k == keys).map(|(_, _, c)| cmd_name(*c)).or_else(|| ORG_OWN.iter().find(|(k, _)| *k == keys).map(|(_, n)| *n)),
                };
                if runs != Some(name) {
                    fails.push(format!("{sec}: {keys} runs {runs:?}, not {name}"));
                }
            }
        }
        assert!(fails.is_empty(), "{}", fails.join("\n"));
        assert!(n >= 40, "{n} keys");
    }

    /// The Packages section lists each package Grimacs has once, and no other.
    #[test]
    fn the_guides_packages_are_the_packages_grimacs_has() {
        let mut listed: Vec<&str> = rows("Packages").into_iter().map(|(p, _)| p).collect();
        let n = listed.len();
        listed.sort();
        listed.dedup();
        assert_eq!(listed.len(), n, "a package listed twice");
        let mut has = gi::PACKAGES.to_vec();
        has.sort();
        assert_eq!(listed, has, "the guide's packages (left) and grimacsinit::PACKAGES (right)");
    }

    /// Every `M-x NAME` in the guide names a command.
    #[test]
    fn every_m_x_name_in_the_guide_is_a_command() {
        let mut names = Vec::new();
        for (i, _) in GUIDE.match_indices("M-x ") {
            let rest = &GUIDE[i + 4..];
            let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '/')).unwrap_or(rest.len());
            if end > 0 {
                names.push(&rest[..end]);
            }
        }
        assert!(names.len() >= 4, "{names:?}");
        let fails: Vec<_> = names.iter().filter(|n| cmd_by_name(n).is_none()).collect();
        assert!(fails.is_empty(), "M-x names no command: {fails:?}");
    }

    /// The guide's emacs-lisp blocks: (the line its `#+begin_src` is on, false, its text), as grimacsrun's tests
    /// take a page's blocks.
    fn recipes() -> Vec<(usize, bool, String)> {
        let mut out = Vec::new();
        let mut open: Option<(usize, String)> = None;
        for (i, line) in GUIDE.lines().enumerate() {
            match open.take() {
                None if line.trim() == "#+begin_src emacs-lisp" => open = Some((i + 1, String::new())),
                None => assert!(!line.trim_start().starts_with("#+begin_src"), "line {}: only emacs-lisp blocks", i + 1),
                Some((at, text)) if line.trim() == "#+end_src" => out.push((at, false, text)),
                Some((at, mut text)) => {
                    text.push_str(line);
                    text.push('\n');
                    open = Some((at, text));
                }
            }
        }
        assert!(open.is_none(), "a block is not closed");
        out
    }

    /// Every recipe loads: no error on a reader or a computer, and no note on a computer (a note is a form Grimacs
    /// does not have).
    #[test]
    fn every_recipe_in_the_guide_loads() {
        let all = recipes();
        assert!(all.len() >= 10, "{} recipes", all.len());
        let fails = crate::grimacsrun::tests::blocks_load("guide", &all);
        assert!(fails.is_empty(), "{}", fails.join("\n"));
    }

    /// What the guide calls not yet in Grimacs is not: no `~NAME~` there is a command, a package or a variable of
    /// Grimacs. When one lands, its line moves to New in Grimacs.
    #[test]
    fn what_the_guide_calls_not_yet_in_grimacs_is_not() {
        let cfg = gi::Config::default();
        let mut names = Vec::new();
        for line in section("Not yet in Grimacs") {
            let mut rest = line;
            while let Some(i) = rest.find('~') {
                let Some(j) = rest[i + 1..].find('~') else { break };
                names.push(&rest[i + 1..i + 1 + j]);
                rest = &rest[i + 2 + j..];
            }
        }
        assert!(names.len() >= 10, "{names:?}");
        let landed: Vec<_> = names.iter().filter(|n| cmd_by_name(n).is_some() || gi::PACKAGES.contains(n) || gi::var_value(&cfg, n).is_some()).collect();
        assert!(landed.is_empty(), "in Grimacs now: move these lines of the guide to New in Grimacs: {landed:?}");
    }

    /// New in Grimacs: versions newest first, the first no later than the app's; each version's lines dated
    /// (`- YYYY-MM-DD: `), newest first.
    #[test]
    fn new_in_grimacs_is_newest_first_and_never_ahead_of_the_app() {
        let num = |s: &str| -> (u32, u32) {
            let mut p = s.split('.').map(|x| x.parse::<u32>().unwrap_or_else(|_| panic!("a version: {s}")));
            (p.next().unwrap(), p.next().unwrap_or(0))
        };
        let app = num(env!("GRIMOIRE_VERSION").split('-').next().unwrap());
        let mut versions = Vec::new();
        let mut dates: Vec<&str> = Vec::new();
        for line in section("New in Grimacs") {
            if let Some(v) = line.strip_prefix("** ") {
                versions.push(num(v.split_whitespace().next().unwrap()));
                dates.clear();
            } else if let Some(item) = line.strip_prefix("- ") {
                let (date, text) = item.split_once(": ").unwrap_or_else(|| panic!("an undated line: {line}"));
                let ok = date.len() == 10 && date.bytes().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == b'-' } else { c.is_ascii_digit() });
                assert!(ok && !text.is_empty(), "a line's date: {line}");
                assert!(dates.last().is_none_or(|d| *d >= date), "not newest first: {line}");
                dates.push(date);
            }
        }
        assert!(!versions.is_empty(), "no version");
        assert!(versions.windows(2).all(|w| w[0] > w[1]), "versions not newest first: {versions:?}");
        assert!(versions[0] <= app, "the guide's {:?} is after the app's {app:?}", versions[0]);
    }
}
