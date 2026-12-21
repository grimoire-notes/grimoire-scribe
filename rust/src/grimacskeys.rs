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
    Messages,
    /// the guide and quickstart, *Grimacs Guide* (grimacsguide.rs, #592)
    Guide,
    Dashboard,
    NodeFind,
    NodeInsert,
    /// completion-at-point (M-TAB): org-roam's link completion, in corfu's popup (grimacscapf.rs, #610)
    CompletionAtPoint,
    RoamBuffer,
    Graph,
    ChordChart,
    DailyToday,
    DailyYesterday,
    DailyTomorrow,
    DailyCapture,
    DailyCaptureYesterday,
    DailyCaptureTomorrow,
    DailyGotoDate,
    DailyCaptureDate,
    DailyNext,
    DailyPrev,
    DailyFindDirectory,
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
    Recentf,
    Revert,
    Recover,
    Butterfly,
    EvilMode,
    OrgPretty,
    OrgIndentMode,
    OnScreenKeyboard,
    Dread,
    MakeDirectory,
    EvalBuffer,
    EvalExpression,
    FindInit,
    DescribeVariable,
    /// text-scale-increase, -decrease, -set: Grimacs's text size (#550)
    TextScaleUp,
    TextScaleDown,
    TextScaleSet,
    /// Ctrl or Command with + (or =) and -: a step at once, no keys after it (#569)
    ZoomIn,
    ZoomOut,
    // (grimacsedit.rs, #551)
    QueryReplace,
    ReplaceString,
    FillParagraph,
    TransposeChars,
    TransposeWords,
    UpcaseWord,
    DowncaseWord,
    CapitalizeWord,
    Occur,
    KmacroStart,
    KmacroEnd,
    KmacroEndAndCall,
    KmacroStartOrCounter,
    KmacroEndOrCall,
    CopyToRegister,
    InsertRegister,
    PointToRegister,
    JumpToRegister,
    KillRectangle,
    YankRectangle,
    OpenRectangle,
    StringRectangle,
    // (grimacsorg.rs, #552)
    OrgCycle,
    GlobalCycle,
    ShowAll,
    MetaUp,
    MetaDown,
    PromoteSubtree,
    DemoteSubtree,
    PriorityUp,
    PriorityDown,
    TodoPrev,
    TodoNext,
    UpdateCookies,
    NarrowSubtree,
    NarrowRegion,
    Widen,
    // (grimacsagenda.rs, #554)
    Agenda,
    AgendaWeek,
    TodoList,
    TimeStamp,
    TimeStampInactive,
    Schedule,
    Deadline,
    // (grimacstable.rs, #555)
    TableCreate,
    TableAlign,
    CtrlCMinus,
    ShiftMetaUp,
    ShiftMetaDown,
    // (grimacsrefile.rs, #555)
    Refile,
    RefileCopy,
    ArchiveSubtree,
    ArchiveTag,
    ArchiveSibling,
    // (grimacsexport.rs, #555)
    Export,
    ExportMdFile,
    ExportMdBuffer,
    ExportHtmlFile,
    ExportHtmlBuffer,
    ExportTextFile,
    ExportTextBuffer,
    // (grimacsroamedit.rs, #612)
    RoamExtractSubtree,
    RoamRefile,
    RoamRefFind,
    RoamPromoteBuffer,
    RoamDemoteBuffer,
}

/// Every key sequence Grimacs binds (DESIGN 1.13, 1.11's dailies), keys as Emacs writes them, space-separated.
pub const BINDINGS: &[(&str, Cmd)] = &[
    ("C-g", Cmd::Quit),
    ("M-x", Cmd::Mx),
    ("C-x C-f", Cmd::FindFile),
    ("C-x C-s", Cmd::Save),
    ("C-x s", Cmd::SaveSome),
    ("C-x b", Cmd::SwitchBuffer),
    ("C-x C-b", Cmd::SwitchBuffer),
    ("C-x k", Cmd::KillBuffer),
    ("C-x C-c", Cmd::SaveKill),
    ("C-x d", Cmd::Dread),
    ("C-x u", Cmd::Undo),
    ("C-x C-+", Cmd::TextScaleUp),
    ("C-x C-=", Cmd::TextScaleUp),
    ("C-x C--", Cmd::TextScaleDown),
    ("C-x C-0", Cmd::TextScaleSet),
    // (the text size on the fly as a browser's or an editor's zoom, #569: Ctrl or Command with + or = up, with - down.
    // In Emacs C-- is negative-argument, which Grimacs does not have)
    ("C-+", Cmd::ZoomIn),
    ("C-=", Cmd::ZoomIn),
    ("C--", Cmd::ZoomOut),
    ("s-+", Cmd::ZoomIn),
    ("s-=", Cmd::ZoomIn),
    ("s--", Cmd::ZoomOut),
    ("C-/", Cmd::Undo),
    ("C-_", Cmd::Undo),
    ("C-x h", Cmd::MarkWhole),
    ("C-x C-x", Cmd::ExchangeMark),
    ("C-SPC", Cmd::SetMark),
    ("C-x r m", Cmd::BookmarkSet),
    ("C-x r b", Cmd::BookmarkJump),
    ("C-x r l", Cmd::BookmarkList),
    ("M-%", Cmd::QueryReplace),
    ("M-q", Cmd::FillParagraph),
    ("C-t", Cmd::TransposeChars),
    ("M-t", Cmd::TransposeWords),
    ("M-u", Cmd::UpcaseWord),
    ("M-l", Cmd::DowncaseWord),
    ("M-c", Cmd::CapitalizeWord),
    ("M-s o", Cmd::Occur),
    ("C-x (", Cmd::KmacroStart),
    ("C-x )", Cmd::KmacroEnd),
    ("C-x e", Cmd::KmacroEndAndCall),
    ("<f3>", Cmd::KmacroStartOrCounter),
    ("<f4>", Cmd::KmacroEndOrCall),
    ("C-x r s", Cmd::CopyToRegister),
    ("C-x r x", Cmd::CopyToRegister),
    ("C-x r i", Cmd::InsertRegister),
    ("C-x r g", Cmd::InsertRegister),
    ("C-x r SPC", Cmd::PointToRegister),
    ("C-x r j", Cmd::JumpToRegister),
    ("C-x r k", Cmd::KillRectangle),
    ("C-x r y", Cmd::YankRectangle),
    ("C-x r o", Cmd::OpenRectangle),
    ("C-x r t", Cmd::StringRectangle),
    ("M-<up>", Cmd::MetaUp),
    ("M-<down>", Cmd::MetaDown),
    ("M-S-<left>", Cmd::PromoteSubtree),
    ("M-S-<right>", Cmd::DemoteSubtree),
    ("C-c #", Cmd::UpdateCookies),
    ("C-x n s", Cmd::NarrowSubtree),
    ("C-x n n", Cmd::NarrowRegion),
    ("C-x n w", Cmd::Widen),
    ("C-c a", Cmd::Agenda),
    ("C-c .", Cmd::TimeStamp),
    ("C-c !", Cmd::TimeStampInactive),
    ("C-c C-s", Cmd::Schedule),
    ("C-c C-d", Cmd::Deadline),
    ("C-c |", Cmd::TableCreate),
    ("C-c -", Cmd::CtrlCMinus),
    ("M-S-<up>", Cmd::ShiftMetaUp),
    ("M-S-<down>", Cmd::ShiftMetaDown),
    ("C-c C-w", Cmd::Refile),
    ("C-c M-w", Cmd::RefileCopy),
    ("C-c $", Cmd::ArchiveSubtree),
    ("C-c C-x C-s", Cmd::ArchiveSubtree),
    ("C-c C-x a", Cmd::ArchiveTag),
    ("C-c C-x A", Cmd::ArchiveSibling),
    ("C-x p p", Cmd::Project),
    ("C-x 1", Cmd::OneWindow),
    ("C-x 2", Cmd::OneWindow),
    ("C-x 3", Cmd::OneWindow),
    ("C-x 0", Cmd::OneWindow),
    ("C-x o", Cmd::OneWindow),
    ("C-h k", Cmd::DescribeKey),
    ("C-h e", Cmd::Messages),
    ("C-h t", Cmd::Guide),
    ("C-c d", Cmd::Dashboard),
    ("C-c n f", Cmd::NodeFind),
    ("C-c n i", Cmd::NodeInsert),
    // (org-roam's completion-at-point functions; C-M-i, Emacs's other key for it, is Ctrl with Alt: AltGr, never a
    // binding here)
    ("M-TAB", Cmd::CompletionAtPoint),
    ("C-c n l", Cmd::RoamBuffer),
    ("C-c n g", Cmd::Graph),
    ("C-c n c", Cmd::ChordChart),
    ("C-c n d d", Cmd::DailyToday),
    ("C-c n d y", Cmd::DailyYesterday),
    ("C-c n d t", Cmd::DailyTomorrow),
    ("C-c n d n", Cmd::DailyCapture),
    ("C-c n d f", Cmd::DailyNext),
    ("C-c n d b", Cmd::DailyPrev),
    ("C-c n d c", Cmd::DailyGotoDate),
    ("C-c n d v", Cmd::DailyCaptureDate),
    ("C-c n d .", Cmd::DailyFindDirectory),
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
    ("M-:", Cmd::EvalExpression),
    ("C-c I", Cmd::FindInit),
    ("C-h v", Cmd::DescribeVariable),
    // Command on a Mac keyboard (Super, the Windows key, elsewhere) is `s-`, as Emacs.app binds it (ns-win.el)
    ("s-a", Cmd::MarkWhole),
    ("s-c", Cmd::CopyRegion),
    ("s-x", Cmd::KillRegion),
    ("s-v", Cmd::Yank),
    ("s-z", Cmd::Undo),
    ("s-S-z", Cmd::Redo),
    ("s-s", Cmd::Save),
    ("s-f", Cmd::SearchFwd),
    ("s-k", Cmd::KillBuffer),
    ("s-u", Cmd::Revert),
    ("s-j", Cmd::ExchangeMark),
    ("s-o", Cmd::FindFile),
    ("s-S-d", Cmd::Dread),
    ("s-<left>", Cmd::LineStart),
    ("s-<right>", Cmd::LineEnd),
    ("s-<up>", Cmd::BufStart),
    ("s-<down>", Cmd::BufEnd),
];

/// Evil mode's leader (SPC in normal and visual state), as Doom Emacs binds it: looked up and listed by which-key as
/// BINDINGS are.
pub const LEADER: &[(&str, Cmd)] = &[
    ("SPC f f", Cmd::FindFile),
    ("SPC f s", Cmd::Save),
    ("SPC f r", Cmd::Recentf),
    ("SPC f P", Cmd::FindInit),
    ("SPC b b", Cmd::SwitchBuffer),
    ("SPC b k", Cmd::KillBuffer),
    ("SPC b s", Cmd::Save),
    ("SPC .", Cmd::FindFile),
    ("SPC ,", Cmd::SwitchBuffer),
    ("SPC :", Cmd::Mx),
    ("SPC h k", Cmd::DescribeKey),
    ("SPC h v", Cmd::DescribeVariable),
    ("SPC q q", Cmd::SaveKill),
    ("SPC n r f", Cmd::NodeFind),
    ("SPC n r i", Cmd::NodeInsert),
    ("SPC n r r", Cmd::RoamBuffer),
    ("SPC n r g", Cmd::Graph),
    ("SPC n r d t", Cmd::DailyToday),
    ("SPC n r d y", Cmd::DailyYesterday),
    ("SPC n r d m", Cmd::DailyTomorrow),
    ("SPC n r n", Cmd::Capture),
    ("SPC n c", Cmd::ChordChart),
    ("SPC t e", Cmd::EvilMode),
    ("SPC d", Cmd::Dashboard),
];

/// The key sequences of a prefix's table: the leader's for `SPC ...`, else BINDINGS.
fn table_of(seq: &str) -> &'static [(&'static str, Cmd)] {
    if seq == "SPC" || seq.starts_with("SPC ") {
        LEADER
    } else {
        BINDINGS
    }
}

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
    ("capitalize-word", Cmd::CapitalizeWord),
    ("completion-at-point", Cmd::CompletionAtPoint),
    ("copy-to-register", Cmd::CopyToRegister),
    ("crux-find-user-init-file", Cmd::FindInit),
    ("dashboard-open", Cmd::Dashboard),
    ("delete-char", Cmd::DeleteChar),
    ("delete-other-windows", Cmd::OneWindow),
    ("delete-window", Cmd::OneWindow),
    ("describe-key", Cmd::DescribeKey),
    ("describe-variable", Cmd::DescribeVariable),
    ("downcase-word", Cmd::DowncaseWord),
    ("dread", Cmd::Dread),
    ("end-of-buffer", Cmd::BufEnd),
    ("eval-buffer", Cmd::EvalBuffer),
    ("eval-expression", Cmd::EvalExpression),
    ("eval-last-sexp", Cmd::Eval),
    ("evil-mode", Cmd::EvilMode),
    ("exchange-point-and-mark", Cmd::ExchangeMark),
    ("execute-extended-command", Cmd::Mx),
    ("fill-paragraph", Cmd::FillParagraph),
    ("find-file", Cmd::FindFile),
    ("find-user-init-file", Cmd::FindInit),
    ("forward-char", Cmd::CharFwd),
    ("forward-word", Cmd::WordFwd),
    ("grimacs-capture-markdown", Cmd::CaptureMarkdown),
    ("grimacs-chord-chart", Cmd::ChordChart),
    ("grimacs-graph", Cmd::Graph),
    ("grimacs-guide", Cmd::Guide),
    ("grimacs-on-screen-keyboard", Cmd::OnScreenKeyboard),
    ("grimacs-zoom-in", Cmd::ZoomIn),
    ("grimacs-zoom-out", Cmd::ZoomOut),
    ("help-with-tutorial", Cmd::Guide),
    ("insert-register", Cmd::InsertRegister),
    ("isearch-backward", Cmd::SearchBack),
    ("isearch-forward", Cmd::SearchFwd),
    ("jump-to-register", Cmd::JumpToRegister),
    ("keyboard-quit", Cmd::Quit),
    ("kill-buffer", Cmd::KillBuffer),
    ("kill-line", Cmd::KillLine),
    ("kill-rectangle", Cmd::KillRectangle),
    ("kill-region", Cmd::KillRegion),
    ("kill-ring-save", Cmd::CopyRegion),
    ("kill-word", Cmd::KillWord),
    ("kmacro-end-and-call-macro", Cmd::KmacroEndAndCall),
    ("kmacro-end-macro", Cmd::KmacroEnd),
    ("kmacro-end-or-call-macro", Cmd::KmacroEndOrCall),
    ("kmacro-start-macro", Cmd::KmacroStart),
    ("kmacro-start-macro-or-insert-counter", Cmd::KmacroStartOrCounter),
    ("make-directory", Cmd::MakeDirectory),
    ("mark-whole-buffer", Cmd::MarkWhole),
    ("move-beginning-of-line", Cmd::LineStart),
    ("move-end-of-line", Cmd::LineEnd),
    ("narrow-to-region", Cmd::NarrowRegion),
    ("next-line", Cmd::LineNext),
    ("occur", Cmd::Occur),
    ("open-rectangle", Cmd::OpenRectangle),
    ("org-agenda", Cmd::Agenda),
    ("org-agenda-list", Cmd::AgendaWeek),
    ("org-archive-subtree", Cmd::ArchiveSubtree),
    ("org-archive-subtree-default", Cmd::ArchiveSubtree),
    ("org-archive-to-archive-sibling", Cmd::ArchiveSibling),
    ("org-ascii-export-as-ascii", Cmd::ExportTextBuffer),
    ("org-ascii-export-to-ascii", Cmd::ExportTextFile),
    ("org-capture-kill", Cmd::CaptureKill),
    ("org-ctrl-c-ctrl-c", Cmd::CtrlCCtrlC),
    ("org-ctrl-c-minus", Cmd::CtrlCMinus),
    ("org-cycle", Cmd::OrgCycle),
    ("org-deadline", Cmd::Deadline),
    ("org-demote-subtree", Cmd::DemoteSubtree),
    ("org-export-dispatch", Cmd::Export),
    ("org-global-cycle", Cmd::GlobalCycle),
    ("org-html-export-as-html", Cmd::ExportHtmlBuffer),
    ("org-html-export-to-html", Cmd::ExportHtmlFile),
    ("org-id-get-create", Cmd::IdGetCreate),
    ("org-indent-mode", Cmd::OrgIndentMode),
    ("org-insert-link", Cmd::InsertLink),
    ("org-mark-ring-goto", Cmd::MarkRingGoto),
    ("org-md-export-as-markdown", Cmd::ExportMdBuffer),
    ("org-md-export-to-markdown", Cmd::ExportMdFile),
    ("org-meta-return", Cmd::MetaReturn),
    ("org-metadown", Cmd::MetaDown),
    ("org-metaleft", Cmd::MetaLeft),
    ("org-metaright", Cmd::MetaRight),
    ("org-metaup", Cmd::MetaUp),
    ("org-move-subtree-down", Cmd::MetaDown),
    ("org-move-subtree-up", Cmd::MetaUp),
    ("org-narrow-to-subtree", Cmd::NarrowSubtree),
    ("org-open-at-point", Cmd::OpenAtPoint),
    ("org-pretty", Cmd::OrgPretty),
    ("org-priority-down", Cmd::PriorityDown),
    ("org-priority-up", Cmd::PriorityUp),
    ("org-promote-subtree", Cmd::PromoteSubtree),
    ("org-refile", Cmd::Refile),
    ("org-refile-copy", Cmd::RefileCopy),
    ("org-roam-alias-add", Cmd::AliasAdd),
    ("org-roam-alias-remove", Cmd::AliasRemove),
    ("org-roam-buffer-toggle", Cmd::RoamBuffer),
    ("org-roam-capture", Cmd::Capture),
    ("org-roam-dailies-capture-date", Cmd::DailyCaptureDate),
    ("org-roam-dailies-capture-today", Cmd::DailyCapture),
    ("org-roam-dailies-capture-tomorrow", Cmd::DailyCaptureTomorrow),
    ("org-roam-dailies-capture-yesterday", Cmd::DailyCaptureYesterday),
    ("org-roam-dailies-find-directory", Cmd::DailyFindDirectory),
    ("org-roam-dailies-goto-date", Cmd::DailyGotoDate),
    ("org-roam-dailies-goto-next-note", Cmd::DailyNext),
    ("org-roam-dailies-goto-previous-note", Cmd::DailyPrev),
    ("org-roam-dailies-goto-today", Cmd::DailyToday),
    ("org-roam-dailies-goto-tomorrow", Cmd::DailyTomorrow),
    ("org-roam-dailies-goto-yesterday", Cmd::DailyYesterday),
    ("org-roam-db-sync", Cmd::DbSync),
    ("org-roam-demote-entire-buffer", Cmd::RoamDemoteBuffer),
    ("org-roam-extract-subtree", Cmd::RoamExtractSubtree),
    ("org-roam-node-find", Cmd::NodeFind),
    ("org-roam-node-insert", Cmd::NodeInsert),
    ("org-roam-node-random", Cmd::NodeRandom),
    ("org-roam-promote-entire-buffer", Cmd::RoamPromoteBuffer),
    ("org-roam-ref-add", Cmd::RefAdd),
    ("org-roam-ref-find", Cmd::RoamRefFind),
    ("org-roam-ref-remove", Cmd::RefRemove),
    ("org-roam-refile", Cmd::RoamRefile),
    ("org-roam-tag-add", Cmd::TagAdd),
    ("org-roam-tag-remove", Cmd::TagRemove),
    ("org-schedule", Cmd::Schedule),
    ("org-set-tags-command", Cmd::SetTags),
    ("org-shiftleft", Cmd::TodoPrev),
    ("org-shiftmetadown", Cmd::ShiftMetaDown),
    ("org-shiftmetaup", Cmd::ShiftMetaUp),
    ("org-shiftright", Cmd::TodoNext),
    ("org-table-align", Cmd::TableAlign),
    ("org-table-create-or-convert-from-region", Cmd::TableCreate),
    ("org-time-stamp", Cmd::TimeStamp),
    ("org-time-stamp-inactive", Cmd::TimeStampInactive),
    ("org-todo", Cmd::Todo),
    ("org-todo-list", Cmd::TodoList),
    ("org-toggle-archive-tag", Cmd::ArchiveTag),
    ("org-update-statistics-cookies", Cmd::UpdateCookies),
    ("other-window", Cmd::OneWindow),
    ("outline-show-all", Cmd::ShowAll),
    ("point-to-register", Cmd::PointToRegister),
    ("previous-line", Cmd::LinePrev),
    ("project-switch-project", Cmd::Project),
    ("query-replace", Cmd::QueryReplace),
    ("recenter-top-bottom", Cmd::Recenter),
    ("recentf", Cmd::Recentf),
    ("recover-this-file", Cmd::Recover),
    ("replace-string", Cmd::ReplaceString),
    ("revert-buffer", Cmd::Revert),
    ("save-buffer", Cmd::Save),
    ("save-buffers-kill-terminal", Cmd::SaveKill),
    ("save-some-buffers", Cmd::SaveSome),
    ("scroll-down-command", Cmd::ScrollDown),
    ("scroll-up-command", Cmd::ScrollUp),
    ("set-mark-command", Cmd::SetMark),
    ("split-window-below", Cmd::OneWindow),
    ("split-window-right", Cmd::OneWindow),
    ("string-rectangle", Cmd::StringRectangle),
    ("switch-to-buffer", Cmd::SwitchBuffer),
    ("text-scale-decrease", Cmd::TextScaleDown),
    ("text-scale-increase", Cmd::TextScaleUp),
    ("text-scale-set", Cmd::TextScaleSet),
    ("transpose-chars", Cmd::TransposeChars),
    ("transpose-words", Cmd::TransposeWords),
    ("undo", Cmd::Undo),
    ("undo-redo", Cmd::Redo),
    ("upcase-word", Cmd::UpcaseWord),
    ("view-echo-area-messages", Cmd::Messages),
    ("widen", Cmd::Widen),
    ("yank", Cmd::Yank),
    ("yank-rectangle", Cmd::YankRectangle),
];

/// which-key's names of the prefixes that hold more prefixes or commands.
const GROUPS: &[(&str, &str)] = &[
    ("C-c n", "+roam"),
    ("C-c n d", "+dailies"),
    ("C-x r", "+registers"),
    ("C-x n", "+narrow"),
    ("C-c C-x", "+org"),
    ("C-x p", "+project"),
    ("C-h", "+help"),
    ("SPC f", "+file"),
    ("SPC b", "+buffer"),
    ("SPC n", "+notes"),
    ("SPC n r", "+roam"),
    ("SPC n r d", "+dailies"),
    ("SPC t", "+toggle"),
    ("SPC h", "+help"),
    ("SPC q", "+quit"),
];

/// which-key's longest description (which-key.el's max-description-length).
pub const WK_DESC_MAX: usize = 27;

/// A key sequence's command's Emacs name: the first M-x name that runs it (`kill-region` for C-w).
pub fn cmd_name(c: Cmd) -> &'static str {
    // (a bound command named by its binding's usual name, where several names run it)
    match c {
        Cmd::OneWindow => "delete-other-windows",
        Cmd::Eval => "eval-last-sexp",
        Cmd::FindInit => "find-user-init-file",
        _ => COMMANDS.iter().find(|(_, k)| *k == c).map_or("", |(n, _)| n),
    }
}

/// M-x's command by its name.
pub fn cmd_by_name(name: &str) -> Option<Cmd> {
    COMMANDS.binary_search_by(|(n, _)| n.cmp(&name)).ok().map(|i| COMMANDS[i].1)
}

/// The chord a paired keyboard's key (Linux evdev code, KEYMOD_* bits) is, as Emacs names it: Meta (Command, Super)
/// is `s-`, as in Emacs.app. None for Ctrl with Alt (AltGr: never a binding) and for a key that has no name here.
pub fn chord_of(code: i32, mods: u32) -> Option<String> {
    let has = |m: i32| mods & m as u32 != 0;
    let (shift, ctrl, alt, meta) = (has(KEYMOD_SHIFT), has(KEYMOD_CTRL), has(KEYMOD_ALT), has(KEYMOD_META));
    if ctrl && alt {
        return None;
    }
    // (META is Command on a Mac, Super or the Windows key elsewhere: Emacs's `s-`, after C- or M-)
    let pre = match (ctrl, alt, meta) {
        (true, _, true) => "C-s-",
        (_, true, true) => "M-s-",
        (_, _, true) => "s-",
        (true, _, _) => "C-",
        (_, true, _) => "M-",
        _ => "",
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
        110 => "<insert>",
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
    chord.starts_with("C-") || chord.starts_with("M-") || chord.starts_with("s-")
}

/// What a key sequence is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    Cmd(Cmd),
    Prefix,
    Undefined,
}

/// A key sequence (chords joined by spaces) looked up in BINDINGS (the leader's in LEADER).
pub fn lookup(seq: &str) -> Lookup {
    let mut prefix = false;
    for &(keys, c) in table_of(seq) {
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
    for &(keys, c) in table_of(prefix) {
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
        // TRANSLATORS: Grimacs's echo area for describe-key (C-h k): the first %s is the keys
        // (C-x C-f), the second the command's name (find-file); keep both as they are. A line of about 1500 px at
        // 44 px; it wraps.
        Lookup::Cmd(c) => cformat!(tr("%s runs the command %s"), seq, cmd_name(c)),
        // TRANSLATORS: Grimacs's echo area when a key bound to nothing is typed (Emacs's words): %s is the keys
        // (C-q). One line of about 1500 px at 44 px.
        _ => cformat!(tr("%s is undefined"), seq),
    }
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
            ("C-x C-b", "switch-to-buffer"),
            ("C-x k", "kill-buffer"),
            ("C-x C-c", "save-buffers-kill-terminal"),
            ("C-x u", "undo"),
            ("C-x C-+", "text-scale-increase"),
            ("C-x C-=", "text-scale-increase"),
            ("C-x C--", "text-scale-decrease"),
            ("C-x C-0", "text-scale-set"),
            ("C-/", "undo"),
            ("C-_", "undo"),
            ("C-x h", "mark-whole-buffer"),
            ("C-x C-x", "exchange-point-and-mark"),
            ("C-SPC", "set-mark-command"),
            ("C-x r m", "bookmark-set"),
            ("C-x r b", "bookmark-jump"),
            ("C-x r l", "bookmark-bmenu-list"),
            ("M-%", "query-replace"),
            ("M-q", "fill-paragraph"),
            ("C-t", "transpose-chars"),
            ("M-t", "transpose-words"),
            ("M-u", "upcase-word"),
            ("M-l", "downcase-word"),
            ("M-c", "capitalize-word"),
            ("M-s o", "occur"),
            ("C-x (", "kmacro-start-macro"),
            ("C-x )", "kmacro-end-macro"),
            ("C-x e", "kmacro-end-and-call-macro"),
            ("<f3>", "kmacro-start-macro-or-insert-counter"),
            ("<f4>", "kmacro-end-or-call-macro"),
            ("C-x r s", "copy-to-register"),
            ("C-x r i", "insert-register"),
            ("C-x r SPC", "point-to-register"),
            ("C-x r j", "jump-to-register"),
            ("C-x r k", "kill-rectangle"),
            ("C-x r y", "yank-rectangle"),
            ("C-x r o", "open-rectangle"),
            ("C-x r t", "string-rectangle"),
            ("M-<up>", "org-metaup"),
            ("M-<down>", "org-metadown"),
            ("M-S-<left>", "org-promote-subtree"),
            ("M-S-<right>", "org-demote-subtree"),
            ("C-c #", "org-update-statistics-cookies"),
            ("C-x n s", "org-narrow-to-subtree"),
            ("C-x n n", "narrow-to-region"),
            ("C-x n w", "widen"),
            ("C-c a", "org-agenda"),
            ("C-c .", "org-time-stamp"),
            ("C-c !", "org-time-stamp-inactive"),
            ("C-c C-s", "org-schedule"),
            ("C-c C-d", "org-deadline"),
            ("C-c |", "org-table-create-or-convert-from-region"),
            ("C-c -", "org-ctrl-c-minus"),
            ("M-S-<up>", "org-shiftmetaup"),
            ("M-S-<down>", "org-shiftmetadown"),
            ("C-c C-w", "org-refile"),
            ("C-c M-w", "org-refile-copy"),
            ("C-c $", "org-archive-subtree"),
            ("C-c C-x C-s", "org-archive-subtree"),
            ("C-c C-x a", "org-toggle-archive-tag"),
            ("C-c C-x A", "org-archive-to-archive-sibling"),
            ("C-x p p", "project-switch-project"),
            ("C-h k", "describe-key"),
            ("C-h e", "view-echo-area-messages"),
            ("C-h t", "grimacs-guide"),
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
        assert_eq!(lookup("M-:"), Lookup::Cmd(Cmd::EvalExpression));
        for p in ["C-x", "C-c", "C-c n", "C-c n d", "C-x r", "C-x p", "C-h"] {
            assert_eq!(lookup(p), Lookup::Prefix, "{p}");
        }
        for u in ["C-q", "C-x C-q", "C-c n z", "a", "C-c C-z"] {
            assert_eq!(lookup(u), Lookup::Undefined, "{u}");
        }
        // the M-x-only commands of DESIGN 1.13 are in M-x's table
        for n in [
            "org-id-get-create", "org-roam-alias-add", "org-roam-alias-remove", "org-roam-tag-add", "org-roam-tag-remove", "org-roam-ref-add",
            "org-roam-ref-remove", "org-roam-node-random", "org-roam-db-sync", "org-roam-capture", "grimacs-capture-markdown", "grimacs-chord-chart",
            "recentf", "revert-buffer", "recover-this-file", "butterfly", "undo-redo", "make-directory",
        ] {
            assert!(cmd_by_name(n).is_some(), "{n}");
        }
    }

    // No key sequence is both a command and the prefix of a longer one, and none is bound twice (the leader's too).
    #[test]
    fn no_key_is_both_a_prefix_and_a_command() {
        for table in [BINDINGS, LEADER] {
            no_prefix_is_a_command(table);
        }
        assert!(LEADER.iter().all(|(k, _)| k.starts_with("SPC ")) && !BINDINGS.iter().any(|(k, _)| k.starts_with("SPC")));
    }

    fn no_prefix_is_a_command(table: &[(&str, Cmd)]) {
        for (i, &(a, _)) in table.iter().enumerate() {
            for &(b, _) in &table[i + 1..] {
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
        // Meta (Command, Super) is Emacs's `s-`, Shift with a letter written as for C- and M-; Ctrl+Alt is never a
        // binding
        assert_eq!(chord_of(45, M).as_deref(), Some("s-x"));
        assert_eq!(chord_of(44, M | S).as_deref(), Some("s-S-z"));
        assert_eq!(chord_of(105, M).as_deref(), Some("s-<left>"));
        assert_eq!(chord_of(31, M | C).as_deref(), Some("C-s-s"));
        assert_eq!(chord_of(31, M | A).as_deref(), Some("M-s-s"));
        assert_eq!(chord_of(45, C | A), None);
        assert_eq!(chord_of(16, C | A | S), None);
        // what Ctrl+X then C+F types resolves
        let seq = format!("{} {}", chord_of(45, C).unwrap(), chord_of(33, C).unwrap());
        assert_eq!(lookup(&seq), Lookup::Cmd(Cmd::FindFile));
        assert!(chord_held("C-x") && chord_held("M-f") && chord_held("s-s") && !chord_held("x") && !chord_held("RET"));
    }

    // The `s-` keys of Emacs.app (docs/GRIMACS.md 2.11) run their commands, and describe-key says so.
    #[test]
    fn the_s_keys_run_emacs_apps_commands() {
        for (keys, name) in [
            ("s-a", "mark-whole-buffer"),
            ("s-c", "kill-ring-save"),
            ("s-x", "kill-region"),
            ("s-v", "yank"),
            ("s-z", "undo"),
            ("s-S-z", "undo-redo"),
            ("s-s", "save-buffer"),
            ("s-f", "isearch-forward"),
            ("s-k", "kill-buffer"),
            ("s-u", "revert-buffer"),
            ("s-j", "exchange-point-and-mark"),
            ("s-o", "find-file"),
            ("s-S-d", "dread"),
            ("s-<left>", "move-beginning-of-line"),
            ("s-<right>", "move-end-of-line"),
            ("s-<up>", "beginning-of-buffer"),
            ("s-<down>", "end-of-buffer"),
        ] {
            match lookup(keys) {
                Lookup::Cmd(c) => assert_eq!(cmd_name(c), name, "{keys}"),
                other => panic!("{keys}: {other:?}"),
            }
        }
        assert_eq!(describe_key_text("s-s"), "s-s runs the command save-buffer");
        // the system's own (quit, close, hide, minimise, the app switcher) stay unbound
        for k in ["s-q", "s-w", "s-h", "s-m", "s-TAB"] {
            assert_eq!(lookup(k), Lookup::Undefined, "{k}");
        }
        assert_eq!(lookup(&chord_of(31, M).unwrap()), Lookup::Cmd(Cmd::Save));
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
        assert_eq!(keys, ["(", ")", "0", "1", "2", "3", "b", "d", "e", "h", "k", "n", "o", "p", "r", "s", "u", "C-+", "C--", "C-0", "C-=", "C-b", "C-c", "C-e", "C-f", "C-s", "C-x"]);
        assert_eq!(x.iter().find(|r| r.key == "d").unwrap().desc, "dread");
        assert_eq!(x.iter().find(|r| r.key == "C-c").unwrap().desc, "save-buffers-kill-terminal");
        assert_eq!(x.iter().find(|r| r.key == "r").unwrap().desc, "+registers");
        assert_eq!(x.iter().find(|r| r.key == "p").unwrap().desc, "+project");
        let c = which_key_rows("C-c");
        assert_eq!(c.iter().find(|r| r.key == "n").unwrap().desc, "+roam");
        let d = which_key_rows("C-c n d");
        // (org-roam-dailies-map's nine, #611)
        assert_eq!(d.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), [".", "b", "c", "d", "f", "n", "t", "v", "y"]);
        let goto = d.iter().find(|r| r.key == "y").unwrap();
        // "org-roam-dailies-goto-yesterday" is 31 characters: cut at 27, the last an ellipsis
        assert_eq!(goto.desc.chars().count(), WK_DESC_MAX);
        assert_eq!(goto.desc, "org-roam-dailies-goto-yest…");
        assert_eq!(wk_cut("find-file"), "find-file");
        assert!(which_key_rows("C-q").is_empty());
    }

    // describe-key says what each key runs.
    #[test]
    fn help_texts_say_what_keys_run() {
        assert_eq!(describe_key_text("C-x C-f"), "C-x C-f runs the command find-file");
        assert_eq!(describe_key_text("C-q"), "C-q is undefined");
    }
}
