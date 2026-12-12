//! Grimacs's key chords, keymap, which-key lists and M-x table (Rust only, Grimacs, issue #492): pure, no screen.
//!
//! - A chord is named as Emacs names it (`C-x`, `M-f`, `RET`, `<left>`, `C-SPC`, `M-<`): Ctrl is `C-`, Alt (Option)
//!   is `M-`, Meta (Cmd, a PC's Windows key) is no chord at all (the text note's CUA keys, edit_key_of), and Ctrl
//!   with Alt (AltGr on many layouts) is never a binding.
//! - BINDINGS is every key sequence and its command; a sequence is a command, a prefix of longer ones, or
//!   undefined (`lookup`), never both a prefix and a command. which-key's rows for a prefix come from it, sorted by
//!   key, the deeper prefixes as `+groups`.
//! - COMMANDS is M-x's table: every command by its Emacs name, sorted, each name once.

use crate::prelude::*;

/// What a key or M-x runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmd {
    Quit,
    Mx,
    FindFile,
    Save,
    SaveSome,
    SwitchBuffer,
    ListBuffers,
    KillBuffer,
    SaveKill,
    Undo,
    Redo,
    MarkWhole,
    ExchangeMark,
    SetMark,
    BookmarkSet,
    BookmarkJump,
    BookmarkList,
    Project,
    OneWindow,
    DescribeKey,
    DescribeBindings,
    Messages,
    Dashboard,
    NodeFind,
    NodeInsert,
    RoamBuffer,
    Graph,
    ChordChart,
    DailyToday,
    DailyYesterday,
    DailyTomorrow,
    DailyCapture,
    DailyNext,
    DailyPrev,
    DailyDate,
    DailyCaptureDate,
    DailyDir,
    Recenter,
    SearchFwd,
    SearchBack,
    ScrollUp,
    ScrollDown,
    BufStart,
    BufEnd,
    CharFwd,
    CharBack,
    LineNext,
    LinePrev,
    LineStart,
    LineEnd,
    WordFwd,
    WordBack,
    DeleteChar,
    KillWord,
    KillWordBack,
    KillLine,
    KillRegion,
    CopyRegion,
    Yank,
    OpenAtPoint,
    InsertLink,
    MarkRingGoto,
    Todo,
    CtrlCCtrlC,
    CaptureKill,
    SetTags,
    MetaReturn,
    MetaLeft,
    MetaRight,
    Eval,
    IdGetCreate,
    AliasAdd,
    AliasRemove,
    TagAdd,
    TagRemove,
    RefAdd,
    RefRemove,
    NodeRandom,
    DbSync,
    Capture,
    CaptureMarkdown,
    Agenda,
    TodoList,
    Recentf,
    Revert,
    Recover,
    Butterfly,
}

/// Every key sequence Grimacs binds (DESIGN 1.13, 1.11's dailies), keys as Emacs writes them, space-separated.
pub const BINDINGS: &[(&str, Cmd)] = &[
    ("C-g", Cmd::Quit),
    ("M-x", Cmd::Mx),
    ("C-x C-f", Cmd::FindFile),
    ("C-x C-s", Cmd::Save),
    ("C-x s", Cmd::SaveSome),
    ("C-x b", Cmd::SwitchBuffer),
    ("C-x C-b", Cmd::ListBuffers),
    ("C-x k", Cmd::KillBuffer),
    ("C-x C-c", Cmd::SaveKill),
    ("C-x u", Cmd::Undo),
    ("C-/", Cmd::Undo),
    ("C-_", Cmd::Undo),
    ("C-x h", Cmd::MarkWhole),
    ("C-x C-x", Cmd::ExchangeMark),
    ("C-SPC", Cmd::SetMark),
    ("C-x r m", Cmd::BookmarkSet),
    ("C-x r b", Cmd::BookmarkJump),
    ("C-x r l", Cmd::BookmarkList),
    ("C-x p p", Cmd::Project),
    ("C-x 1", Cmd::OneWindow),
    ("C-x 2", Cmd::OneWindow),
    ("C-x 3", Cmd::OneWindow),
    ("C-x 0", Cmd::OneWindow),
    ("C-x o", Cmd::OneWindow),
    ("C-h k", Cmd::DescribeKey),
    ("C-h b", Cmd::DescribeBindings),
    ("C-h e", Cmd::Messages),
    ("C-c d", Cmd::Dashboard),
    ("C-c n f", Cmd::NodeFind),
    ("C-c n i", Cmd::NodeInsert),
    ("C-c n l", Cmd::RoamBuffer),
    ("C-c n g", Cmd::Graph),
    ("C-c n c", Cmd::ChordChart),
    ("C-c n d d", Cmd::DailyToday),
    ("C-c n d y", Cmd::DailyYesterday),
    ("C-c n d t", Cmd::DailyTomorrow),
    ("C-c n d n", Cmd::DailyCapture),
    ("C-c n d f", Cmd::DailyNext),
    ("C-c n d b", Cmd::DailyPrev),
    ("C-c n d c", Cmd::DailyDate),
    ("C-c n d v", Cmd::DailyCaptureDate),
    ("C-c n d .", Cmd::DailyDir),
    ("C-l", Cmd::Recenter),
    ("C-s", Cmd::SearchFwd),
    ("C-r", Cmd::SearchBack),
    ("C-v", Cmd::ScrollUp),
    ("M-v", Cmd::ScrollDown),
    ("M-<", Cmd::BufStart),
    ("M->", Cmd::BufEnd),
    ("C-f", Cmd::CharFwd),
    ("C-b", Cmd::CharBack),
    ("C-n", Cmd::LineNext),
    ("C-p", Cmd::LinePrev),
    ("C-a", Cmd::LineStart),
    ("C-e", Cmd::LineEnd),
    ("M-f", Cmd::WordFwd),
    ("M-b", Cmd::WordBack),
    ("C-d", Cmd::DeleteChar),
    ("M-d", Cmd::KillWord),
    ("M-DEL", Cmd::KillWordBack),
    ("C-k", Cmd::KillLine),
    ("C-w", Cmd::KillRegion),
    ("M-w", Cmd::CopyRegion),
    ("C-y", Cmd::Yank),
    ("C-c C-o", Cmd::OpenAtPoint),
    ("C-c C-l", Cmd::InsertLink),
    ("C-c &", Cmd::MarkRingGoto),
    ("C-c C-t", Cmd::Todo),
    ("C-c C-c", Cmd::CtrlCCtrlC),
    ("C-c C-k", Cmd::CaptureKill),
    ("C-c C-q", Cmd::SetTags),
    ("M-RET", Cmd::MetaReturn),
    ("M-<left>", Cmd::MetaLeft),
    ("M-<right>", Cmd::MetaRight),
    ("C-x C-e", Cmd::Eval),
    ("M-:", Cmd::Eval),
];

/// M-x's table: every command by its Emacs name, sorted, each name once (several names may run one command).
pub const COMMANDS: &[(&str, Cmd)] = &[
    ("backward-char", Cmd::CharBack),
    ("backward-kill-word", Cmd::KillWordBack),
    ("backward-word", Cmd::WordBack),
    ("beginning-of-buffer", Cmd::BufStart),
    ("bookmark-bmenu-list", Cmd::BookmarkList),
    ("bookmark-jump", Cmd::BookmarkJump),
    ("bookmark-set", Cmd::BookmarkSet),
    ("butterfly", Cmd::Butterfly),
    ("dashboard-open", Cmd::Dashboard),
    ("delete-char", Cmd::DeleteChar),
    ("delete-other-windows", Cmd::OneWindow),
    ("delete-window", Cmd::OneWindow),
    ("describe-bindings", Cmd::DescribeBindings),
    ("describe-key", Cmd::DescribeKey),
    ("end-of-buffer", Cmd::BufEnd),
    ("eval-expression", Cmd::Eval),
    ("eval-last-sexp", Cmd::Eval),
    ("exchange-point-and-mark", Cmd::ExchangeMark),
    ("execute-extended-command", Cmd::Mx),
    ("find-file", Cmd::FindFile),
    ("forward-char", Cmd::CharFwd),
    ("forward-word", Cmd::WordFwd),
    ("grimacs-capture-markdown", Cmd::CaptureMarkdown),
    ("grimacs-chord-chart", Cmd::ChordChart),
    ("grimacs-graph", Cmd::Graph),
    ("isearch-backward", Cmd::SearchBack),
    ("isearch-forward", Cmd::SearchFwd),
    ("keyboard-quit", Cmd::Quit),
    ("kill-buffer", Cmd::KillBuffer),
    ("kill-line", Cmd::KillLine),
    ("kill-region", Cmd::KillRegion),
    ("kill-ring-save", Cmd::CopyRegion),
    ("kill-word", Cmd::KillWord),
    ("list-buffers", Cmd::ListBuffers),
    ("mark-whole-buffer", Cmd::MarkWhole),
    ("move-beginning-of-line", Cmd::LineStart),
    ("move-end-of-line", Cmd::LineEnd),
    ("next-line", Cmd::LineNext),
    ("org-agenda", Cmd::Agenda),
    ("org-capture-kill", Cmd::CaptureKill),
    ("org-ctrl-c-ctrl-c", Cmd::CtrlCCtrlC),
    ("org-id-get-create", Cmd::IdGetCreate),
    ("org-insert-link", Cmd::InsertLink),
    ("org-mark-ring-goto", Cmd::MarkRingGoto),
    ("org-meta-return", Cmd::MetaReturn),
    ("org-metaleft", Cmd::MetaLeft),
    ("org-metaright", Cmd::MetaRight),
    ("org-open-at-point", Cmd::OpenAtPoint),
    ("org-roam-alias-add", Cmd::AliasAdd),
    ("org-roam-alias-remove", Cmd::AliasRemove),
    ("org-roam-buffer-toggle", Cmd::RoamBuffer),
    ("org-roam-capture", Cmd::Capture),
    ("org-roam-dailies-capture-date", Cmd::DailyCaptureDate),
    ("org-roam-dailies-capture-today", Cmd::DailyCapture),
    ("org-roam-dailies-find-directory", Cmd::DailyDir),
    ("org-roam-dailies-goto-date", Cmd::DailyDate),
    ("org-roam-dailies-goto-next-note", Cmd::DailyNext),
    ("org-roam-dailies-goto-previous-note", Cmd::DailyPrev),
    ("org-roam-dailies-goto-today", Cmd::DailyToday),
    ("org-roam-dailies-goto-tomorrow", Cmd::DailyTomorrow),
    ("org-roam-dailies-goto-yesterday", Cmd::DailyYesterday),
    ("org-roam-db-sync", Cmd::DbSync),
    ("org-roam-node-find", Cmd::NodeFind),
    ("org-roam-node-insert", Cmd::NodeInsert),
    ("org-roam-node-random", Cmd::NodeRandom),
    ("org-roam-ref-add", Cmd::RefAdd),
    ("org-roam-ref-remove", Cmd::RefRemove),
    ("org-roam-tag-add", Cmd::TagAdd),
    ("org-roam-tag-remove", Cmd::TagRemove),
    ("org-set-tags-command", Cmd::SetTags),
    ("org-todo", Cmd::Todo),
    ("org-todo-list", Cmd::TodoList),
    ("other-window", Cmd::OneWindow),
    ("previous-line", Cmd::LinePrev),
    ("project-switch-project", Cmd::Project),
    ("recenter-top-bottom", Cmd::Recenter),
    ("recentf", Cmd::Recentf),
    ("recover-this-file", Cmd::Recover),
    ("revert-buffer", Cmd::Revert),
    ("save-buffer", Cmd::Save),
    ("save-buffers-kill-terminal", Cmd::SaveKill),
    ("save-some-buffers", Cmd::SaveSome),
    ("scroll-down-command", Cmd::ScrollDown),
    ("scroll-up-command", Cmd::ScrollUp),
    ("set-mark-command", Cmd::SetMark),
    ("split-window-below", Cmd::OneWindow),
    ("split-window-right", Cmd::OneWindow),
    ("switch-to-buffer", Cmd::SwitchBuffer),
    ("undo", Cmd::Undo),
    ("undo-redo", Cmd::Redo),
    ("view-echo-area-messages", Cmd::Messages),
    ("yank", Cmd::Yank),
];

/// which-key's names of the prefixes that hold more prefixes or commands.
const GROUPS: &[(&str, &str)] = &[
    ("C-c n", "+roam"),
    ("C-c n d", "+dailies"),
    ("C-x r", "+bookmarks"),
    ("C-x p", "+project"),
    ("C-h", "+help"),
];

/// which-key's longest description (which-key.el's max-description-length).
pub const WK_DESC_MAX: usize = 27;

/// A key sequence's command's Emacs name: the first M-x name that runs it (`kill-region` for C-w).
pub fn cmd_name(c: Cmd) -> &'static str {
    // (a bound command named by its binding's usual name, where several names run it)
    match c {
        Cmd::OneWindow => "delete-other-windows",
        Cmd::Eval => "eval-last-sexp",
        _ => COMMANDS.iter().find(|(_, k)| *k == c).map_or("", |(n, _)| n),
    }
}

/// M-x's command by its name.
pub fn cmd_by_name(name: &str) -> Option<Cmd> {
    COMMANDS.binary_search_by(|(n, _)| n.cmp(&name)).ok().map(|i| COMMANDS[i].1)
}

/// The chord a paired keyboard's key (Linux evdev code, KEYMOD_* bits) is, as Emacs names it. None for Meta (Cmd)
/// held, which is the text note's CUA keys (edit_key_of), for Ctrl with Alt (AltGr: never a binding), and for a key
/// that has no name here.
pub fn chord_of(code: i32, mods: u32) -> Option<String> {
    let has = |m: i32| mods & m as u32 != 0;
    let (shift, ctrl, alt, meta) = (has(KEYMOD_SHIFT), has(KEYMOD_CTRL), has(KEYMOD_ALT), has(KEYMOD_META));
    if meta || (ctrl && alt) {
        return None;
    }
    let pre = if ctrl {
        "C-"
    } else if alt {
        "M-"
    } else {
        ""
    };
    let special = match code {
        1 => "ESC",
        14 => "DEL",
        15 if shift => return (pre.is_empty()).then(|| "<backtab>".to_string()),
        15 => "TAB",
        28 | 96 => "RET",
        57 => "SPC",
        102 => "<home>",
        103 => "<up>",
        104 => "<prior>",
        105 => "<left>",
        106 => "<right>",
        107 => "<end>",
        108 => "<down>",
        109 => "<next>",
        111 => "<deletechar>",
        59..=68 => return Some(format!("{pre}{}<f{}>", if shift { "S-" } else { "" }, code - 58)),
        _ => "",
    };
    if !special.is_empty() {
        let s = if shift && code != 57 { "S-" } else { "" };
        return Some(format!("{pre}{s}{special}"));
    }
    let ch = char::from_u32(keyboard_hw_char(code, mods & KEYMOD_SHIFT as u32)?)?;
    if !pre.is_empty() && ch.is_ascii_uppercase() {
        return Some(format!("{pre}S-{}", ch.to_ascii_lowercase()));
    }
    Some(format!("{pre}{ch}"))
}

/// Whether a chord names a key with Ctrl or Alt held (a command's, never typing).
pub fn chord_held(chord: &str) -> bool {
    chord.starts_with("C-") || chord.starts_with("M-")
}

/// What a key sequence is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    Cmd(Cmd),
    Prefix,
    Undefined,
}

/// A key sequence (chords joined by spaces) looked up in BINDINGS.
pub fn lookup(seq: &str) -> Lookup {
    let mut prefix = false;
    for &(keys, c) in BINDINGS {
        if keys == seq {
            return Lookup::Cmd(c);
        }
        if keys.len() > seq.len() && keys.starts_with(seq) && keys.as_bytes()[seq.len()] == b' ' {
            prefix = true;
        }
    }
    if prefix {
        Lookup::Prefix
    } else {
        Lookup::Undefined
    }
}

/// The keys bound to a command, joined by ", " (describe-bindings and the dashboard's own), "" for none.
pub fn keys_of(c: Cmd) -> String {
    BINDINGS.iter().filter(|(_, k)| *k == c).map(|(s, _)| *s).collect::<Vec<_>>().join(", ")
}

/// One row of which-key's sheet: the next key, and what it does (a command's name, or a `+group`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WkRow {
    pub key: String,
    pub desc: String,
    pub group: bool,
}

/// A description cut to which-key's longest, the last character kept being `…` when cut.
pub fn wk_cut(s: &str) -> String {
    if s.chars().count() <= WK_DESC_MAX {
        return s.to_string();
    }
    let mut t: String = s.chars().take(WK_DESC_MAX - 1).collect();
    t.push('…');
    t
}

/// The order which-key lists keys in: plain keys first (by their letter, then case), then those with modifiers.
fn key_order(k: &str) -> (bool, String, String) {
    (chord_held(k), k.to_ascii_lowercase(), k.to_string())
}

/// which-key's rows for a prefix (`C-c n`): every key that may follow it, sorted by key, a key that leads to more
/// keys a `+group`.
pub fn which_key_rows(prefix: &str) -> Vec<WkRow> {
    let mut rows: Vec<WkRow> = Vec::new();
    let head = format!("{prefix} ");
    for &(keys, c) in BINDINGS {
        let Some(rest) = keys.strip_prefix(&head) else { continue };
        let (key, more) = match rest.split_once(' ') {
            Some((k, _)) => (k, true),
            None => (rest, false),
        };
        if rows.iter().any(|r| r.key == key) {
            continue;
        }
        let desc = if more {
            let p = format!("{prefix} {key}");
            GROUPS.iter().find(|(g, _)| *g == p).map_or_else(|| format!("+{key}"), |(_, n)| n.to_string())
        } else {
            wk_cut(cmd_name(c))
        };
        rows.push(WkRow { key: key.to_string(), desc, group: more });
    }
    rows.sort_by_key(|r| key_order(&r.key));
    rows
}

/// describe-key's text for a key sequence: "C-x C-f runs the command find-file", or "%s is undefined".
pub fn describe_key_text(seq: &str) -> String {
    match lookup(seq) {
        // TRANSLATORS: the *Help* buffer's line for Grimacs's describe-key (C-h k): the first %s is the keys
        // (C-x C-f), the second the command's name (find-file); keep both as they are. A line of about 1500 px at
        // 44 px; it wraps.
        Lookup::Cmd(c) => cformat!(tr("%s runs the command %s"), seq, cmd_name(c)),
        // TRANSLATORS: Grimacs's echo area when a key bound to nothing is typed (Emacs's words): %s is the keys
        // (C-q). One line of about 1500 px at 44 px.
        _ => cformat!(tr("%s is undefined"), seq),
    }
}

/// describe-bindings's text (the *Help* buffer, Org): every binding, grouped by its prefix, each line
/// `KEYS<padding>COMMAND`.
pub fn describe_bindings_text() -> String {
    let mut groups: Vec<(String, Vec<(&str, Cmd)>)> = Vec::new();
    for &(keys, c) in BINDINGS {
        let g = keys.rsplit_once(' ').map_or("", |(p, _)| p).to_string();
        match groups.iter_mut().find(|(p, _)| *p == g) {
            Some((_, v)) => v.push((keys, c)),
            None => groups.push((g, vec![(keys, c)])),
        }
    }
    groups.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = String::new();
    for (g, v) in groups {
        out.push_str(&format!("* {}\n", if g.is_empty() { "global-map" } else { &g }));
        for (keys, c) in v {
            out.push_str(&format!("{keys:<16}{}\n", cmd_name(c)));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: u32 = KEYMOD_CTRL as u32;
    const S: u32 = KEYMOD_SHIFT as u32;
    const A: u32 = KEYMOD_ALT as u32;
    const M: u32 = KEYMOD_META as u32;

    // Every row of DESIGN 1.13 and 1.11's dailies resolves to its command.
    #[test]
    fn the_keymap_resolves_every_designed_row() {
        let rows: &[(&str, &str)] = &[
            ("C-g", "keyboard-quit"),
            ("M-x", "execute-extended-command"),
            ("C-x C-f", "find-file"),
            ("C-x C-s", "save-buffer"),
            ("C-x s", "save-some-buffers"),
            ("C-x b", "switch-to-buffer"),
            ("C-x C-b", "list-buffers"),
            ("C-x k", "kill-buffer"),
            ("C-x C-c", "save-buffers-kill-terminal"),
            ("C-x u", "undo"),
            ("C-/", "undo"),
            ("C-_", "undo"),
            ("C-x h", "mark-whole-buffer"),
            ("C-x C-x", "exchange-point-and-mark"),
            ("C-SPC", "set-mark-command"),
            ("C-x r m", "bookmark-set"),
            ("C-x r b", "bookmark-jump"),
            ("C-x r l", "bookmark-bmenu-list"),
            ("C-x p p", "project-switch-project"),
            ("C-h k", "describe-key"),
            ("C-h b", "describe-bindings"),
            ("C-h e", "view-echo-area-messages"),
            ("C-c d", "dashboard-open"),
            ("C-c n f", "org-roam-node-find"),
            ("C-c n i", "org-roam-node-insert"),
            ("C-c n l", "org-roam-buffer-toggle"),
            ("C-c n g", "grimacs-graph"),
            ("C-c n c", "grimacs-chord-chart"),
            ("C-c n d d", "org-roam-dailies-goto-today"),
            ("C-c n d y", "org-roam-dailies-goto-yesterday"),
            ("C-c n d t", "org-roam-dailies-goto-tomorrow"),
            ("C-c n d n", "org-roam-dailies-capture-today"),
            ("C-c n d f", "org-roam-dailies-goto-next-note"),
            ("C-c n d b", "org-roam-dailies-goto-previous-note"),
            ("C-c n d c", "org-roam-dailies-goto-date"),
            ("C-c n d v", "org-roam-dailies-capture-date"),
            ("C-c n d .", "org-roam-dailies-find-directory"),
            ("C-l", "recenter-top-bottom"),
            ("C-s", "isearch-forward"),
            ("C-r", "isearch-backward"),
            ("C-v", "scroll-up-command"),
            ("M-v", "scroll-down-command"),
            ("M-<", "beginning-of-buffer"),
            ("M->", "end-of-buffer"),
            ("C-f", "forward-char"),
            ("C-b", "backward-char"),
            ("C-n", "next-line"),
            ("C-p", "previous-line"),
            ("C-a", "move-beginning-of-line"),
            ("C-e", "move-end-of-line"),
            ("M-f", "forward-word"),
            ("M-b", "backward-word"),
            ("C-d", "delete-char"),
            ("M-d", "kill-word"),
            ("M-DEL", "backward-kill-word"),
            ("C-k", "kill-line"),
            ("C-w", "kill-region"),
            ("M-w", "kill-ring-save"),
            ("C-y", "yank"),
            ("C-c C-o", "org-open-at-point"),
            ("C-c C-l", "org-insert-link"),
            ("C-c &", "org-mark-ring-goto"),
            ("C-c C-t", "org-todo"),
            ("C-c C-c", "org-ctrl-c-ctrl-c"),
            ("C-c C-k", "org-capture-kill"),
            ("C-c C-q", "org-set-tags-command"),
            ("M-RET", "org-meta-return"),
            ("M-<left>", "org-metaleft"),
            ("M-<right>", "org-metaright"),
            ("C-x C-e", "eval-last-sexp"),
        ];
        for (keys, name) in rows {
            assert_eq!(lookup(keys), Lookup::Cmd(cmd_by_name(name).unwrap()), "{keys}");
        }
        for k in ["C-x 1", "C-x 2", "C-x 3", "C-x 0", "C-x o"] {
            assert_eq!(lookup(k), Lookup::Cmd(Cmd::OneWindow), "{k}");
        }
        assert_eq!(lookup("M-:"), Lookup::Cmd(Cmd::Eval));
        for p in ["C-x", "C-c", "C-c n", "C-c n d", "C-x r", "C-x p", "C-h"] {
            assert_eq!(lookup(p), Lookup::Prefix, "{p}");
        }
        for u in ["C-q", "C-x C-q", "C-c n z", "a", "C-c C-x"] {
            assert_eq!(lookup(u), Lookup::Undefined, "{u}");
        }
        // the M-x-only commands of DESIGN 1.13 are in M-x's table
        for n in [
            "org-id-get-create", "org-roam-alias-add", "org-roam-alias-remove", "org-roam-tag-add", "org-roam-tag-remove", "org-roam-ref-add",
            "org-roam-ref-remove", "org-roam-node-random", "org-roam-db-sync", "org-roam-capture", "grimacs-capture-markdown", "grimacs-chord-chart",
            "org-agenda", "org-todo-list", "recentf", "revert-buffer", "recover-this-file", "butterfly", "undo-redo",
        ] {
            assert!(cmd_by_name(n).is_some(), "{n}");
        }
    }

    // No key sequence is both a command and the prefix of a longer one, and none is bound twice.
    #[test]
    fn no_key_is_both_a_prefix_and_a_command() {
        for (i, &(a, _)) in BINDINGS.iter().enumerate() {
            for &(b, _) in &BINDINGS[i + 1..] {
                assert_ne!(a, b, "bound twice");
                let pa = format!("{a} ");
                let pb = format!("{b} ");
                assert!(!b.starts_with(&pa) && !a.starts_with(&pb), "{a} / {b}");
            }
        }
    }

    // M-x's names are unique and sorted (binary search finds each), and every bound command has a name.
    #[test]
    fn mx_names_are_unique_and_sorted() {
        for w in COMMANDS.windows(2) {
            assert!(w[0].0 < w[1].0, "{} / {}", w[0].0, w[1].0);
        }
        for &(n, c) in COMMANDS {
            assert_eq!(cmd_by_name(n), Some(c), "{n}");
        }
        for &(_, c) in BINDINGS {
            assert!(!cmd_name(c).is_empty(), "{c:?}");
        }
        assert_eq!(cmd_name(Cmd::KillRegion), "kill-region");
        assert_eq!(cmd_name(Cmd::OneWindow), "delete-other-windows");
    }

    // Chords as Emacs names them: Ctrl C-, Alt M-, the special keys by name, Shift giving the character; Meta (Cmd)
    // and Ctrl with Alt are none.
    #[test]
    fn chords_are_named_as_emacs_names_them() {
        assert_eq!(chord_of(45, C).as_deref(), Some("C-x"));
        assert_eq!(chord_of(45, A).as_deref(), Some("M-x"));
        assert_eq!(chord_of(45, 0).as_deref(), Some("x"));
        assert_eq!(chord_of(45, S).as_deref(), Some("X"));
        assert_eq!(chord_of(57, C).as_deref(), Some("C-SPC"));
        assert_eq!(chord_of(53, C).as_deref(), Some("C-/"));
        assert_eq!(chord_of(12, C | S).as_deref(), Some("C-_"));
        assert_eq!(chord_of(51, A | S).as_deref(), Some("M-<"));
        assert_eq!(chord_of(52, A | S).as_deref(), Some("M->"));
        assert_eq!(chord_of(39, A | S).as_deref(), Some("M-:"));
        assert_eq!(chord_of(8, S).as_deref(), Some("&"));
        assert_eq!(chord_of(28, A).as_deref(), Some("M-RET"));
        assert_eq!(chord_of(14, A).as_deref(), Some("M-DEL"));
        assert_eq!(chord_of(105, A).as_deref(), Some("M-<left>"));
        assert_eq!(chord_of(106, A).as_deref(), Some("M-<right>"));
        assert_eq!(chord_of(28, 0).as_deref(), Some("RET"));
        assert_eq!(chord_of(15, 0).as_deref(), Some("TAB"));
        assert_eq!(chord_of(15, S).as_deref(), Some("<backtab>"));
        assert_eq!(chord_of(1, 0).as_deref(), Some("ESC"));
        assert_eq!(chord_of(2, 0).as_deref(), Some("1"));
        assert_eq!(chord_of(30, C | S).as_deref(), Some("C-S-a"));
        // Meta is the CUA keys; Ctrl+Alt is never a binding
        assert_eq!(chord_of(45, M), None);
        assert_eq!(chord_of(31, M | S), None);
        assert_eq!(chord_of(45, C | A), None);
        assert_eq!(chord_of(16, C | A | S), None);
        // what Ctrl+X then C+F types resolves
        let seq = format!("{} {}", chord_of(45, C).unwrap(), chord_of(33, C).unwrap());
        assert_eq!(lookup(&seq), Lookup::Cmd(Cmd::FindFile));
        assert!(chord_held("C-x") && chord_held("M-f") && !chord_held("x") && !chord_held("RET"));
    }

    // which-key's rows for C-c n and C-x: sorted by key, the deeper prefixes as +groups, descriptions cut at 27.
    #[test]
    fn which_key_rows_for_c_c_n_and_c_x() {
        let n = which_key_rows("C-c n");
        let keys: Vec<&str> = n.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["c", "d", "f", "g", "i", "l"]);
        assert_eq!(n[1], WkRow { key: "d".into(), desc: "+dailies".into(), group: true });
        assert_eq!(n[2].desc, "org-roam-node-find");
        assert!(!n[2].group);
        let x = which_key_rows("C-x");
        let keys: Vec<&str> = x.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["0", "1", "2", "3", "b", "h", "k", "o", "p", "r", "s", "u", "C-b", "C-c", "C-e", "C-f", "C-s", "C-x"]);
        assert_eq!(x.iter().find(|r| r.key == "r").unwrap().desc, "+bookmarks");
        assert_eq!(x.iter().find(|r| r.key == "p").unwrap().desc, "+project");
        let c = which_key_rows("C-c");
        assert_eq!(c.iter().find(|r| r.key == "n").unwrap().desc, "+roam");
        let d = which_key_rows("C-c n d");
        assert_eq!(d.len(), 9);
        let goto = d.iter().find(|r| r.key == "b").unwrap();
        // "org-roam-dailies-goto-previous-note" is 35 characters: cut at 27, the last an ellipsis
        assert_eq!(goto.desc.chars().count(), WK_DESC_MAX);
        assert_eq!(goto.desc, "org-roam-dailies-goto-prev…");
        assert_eq!(wk_cut("find-file"), "find-file");
        assert!(which_key_rows("C-q").is_empty());
    }

    // describe-key and describe-bindings say what each key runs.
    #[test]
    fn help_texts_say_what_keys_run() {
        assert_eq!(describe_key_text("C-x C-f"), "C-x C-f runs the command find-file");
        assert_eq!(describe_key_text("C-q"), "C-q is undefined");
        let b = describe_bindings_text();
        assert!(b.contains("* C-c n\n"));
        assert!(b.contains("C-c n f         org-roam-node-find\n"));
        assert!(b.contains("* global-map\n"));
        assert_eq!(keys_of(Cmd::Undo), "C-x u, C-/, C-_");
    }
}
