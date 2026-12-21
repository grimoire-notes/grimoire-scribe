//! Grimacs's init file (Rust only, Grimacs, issue #548; docs/GRIMACS.md 2.12, docs/GRIMACS-INIT.md): where it is,
//! the one function that reads its folder's files, and its forms applied to a Config, as data: a fixed set of
//! forms, each doing what keys can do. Nothing here runs a program, opens a connection or evaluates Lisp.
//!
//! - `init_dir` says where the folder is; `init_read` is the one read of its files (the only file use here).
//! - `load` builds a Config from the defaults and the file (and what it loads), the top-level form the unit: a form
//!   is applied whole or skipped whole, its errors and notes kept as warnings (`*Warnings*`).
//! - `lookup`, `which_key_rows` and `describe_key_text` read the keys through the six levels of design 4.6.B, the
//!   user's maps first, then the built-in tables of grimacskeys.rs.
//! - The steps a command of the user's runs are grimacsrun.rs's to run.

use crate::cformat;
use crate::gfile::FileReach;
use crate::grimacskeys::{chord_held, cmd_by_name, cmd_name, wk_cut, Cmd, BINDINGS, COMMANDS, LEADER};
use crate::grimacsread::{read_all, Limit, ReadErrKind, Sexp};
use crate::i18n::tr;
use crate::orgline::{BlankBefore, NewEntryBlank};

/// Reading: the most bytes of one file, files in all, and bytes in all.
pub const FILE_MAX: usize = 256 * 1024;
pub const FILES_MAX: usize = 8;
pub const TOTAL_MAX: usize = 1024 * 1024;
/// Definitions: key bindings, commands, steps of one command, keys of one macro, functions of one hook.
pub const BINDS_MAX: usize = 1000;
pub const CMDS_MAX: usize = 500;
pub const STEPS_MAX: usize = 64;
pub const MACRO_KEYS_MAX: usize = 256;
pub const HOOK_MAX: usize = 64;
/// The init file's own variables: the most settings of them, and the most bytes their names and values hold.
pub const VARS_MAX: usize = 1000;
pub const VAR_BYTES_MAX: usize = 256 * 1024;
/// The most keys in one sequence, and the most times `(COMMAND N)` runs a command.
pub const KEYS_MAX: usize = 6;
pub const COUNT_MAX: i64 = 1000;
/// The lines `*Warnings*` shows.
pub const WARNINGS_SHOWN: usize = 200;

/// The keys an init file can never bind or unbind: the ways back.
pub const RESERVED: [&str; 3] = ["C-g", "ESC", "M-x"];

/// The packages Grimacs has: use-package runs their blocks, and featurep is t for them (and for `grimacs`).
pub const PACKAGES: &[&str] = &[
    "bookmark", "corfu", "crux", "dashboard", "dired", "emacs", "evil", "evil-collection", "markdown-mode", "md-roam", "org", "org-roam", "org-roam-dailies", "recentf",
    "savehist", "saveplace", "vertico", "which-key",
];

/// Calls accepted quietly: Grimacs already behaves so, or has nothing to set (design 4.6.F).
const QUIET_CALLS: &[&str] = &[
    "delete-selection-mode", "dashboard-setup-startup-hook", "evil-collection-init", "global-auto-revert-mode", "global-visual-line-mode", "menu-bar-mode",
    "org-roam-db-autosync-mode", "org-roam-setup", "package-initialize", "package-install", "package-refresh-contents", "prefer-coding-system", "provide", "put", "recentf-mode",
    "save-place-mode", "savehist-mode", "scroll-bar-mode", "server-start", "set-default-coding-systems", "set-language-environment", "straight-use-package",
    "tool-bar-mode", "vertico-mode", "visual-line-mode",
];

/// Features `require` takes quietly besides PACKAGES: Emacs's own libraries, which have nothing to set here.
const QUIET_FEATURES: &[&str] = &["bind-key", "cl-lib", "package", "seq", "server", "subr-x", "use-package"];

/// Variables accepted quietly.
const QUIET_VARS: &[&str] = &["custom-file", "gc-cons-threshold", "load-path", "package-archives"];

/// Calls that set fonts, faces and themes: one note pointing at Settings.
const FACE_CALLS: &[&str] = &["custom-set-faces", "enable-theme", "load-theme", "set-face-attribute", "set-face-font", "set-frame-font"];

/// The hooks Grimacs runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookId {
    AfterInit,
    EmacsStartup,
    FindFile,
    OrgMode,
    MarkdownMode,
    TextMode,
    ELispMode,
    DiredMode,
    BeforeSave,
    AfterSave,
}

const HOOKS: &[(&str, HookId)] = &[
    ("after-init-hook", HookId::AfterInit),
    ("after-save-hook", HookId::AfterSave),
    ("before-save-hook", HookId::BeforeSave),
    ("dired-mode-hook", HookId::DiredMode),
    ("emacs-lisp-mode-hook", HookId::ELispMode),
    ("emacs-startup-hook", HookId::EmacsStartup),
    ("find-file-hook", HookId::FindFile),
    ("markdown-mode-hook", HookId::MarkdownMode),
    ("org-mode-hook", HookId::OrgMode),
    ("text-mode-hook", HookId::TextMode),
];

/// Commands that leave Grimacs, which the startup hooks refuse.
const LEAVING: &[Cmd] = &[Cmd::SaveKill, Cmd::Butterfly];

// ---- where it is ----

/// The init folder: a computer's (`~/.grimacs.d`, or `<config_home>/grimacs`), absolute; or the data root's
/// `grimacs` folder, reached through roam.rs's config resolvers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum InitDir {
    Home(String),
    #[default]
    Data,
}

/// Where the init folder is: with a files reach, `<home>/.grimacs.d`, or `<config_home>/grimacs` when that is a
/// folder and `.grimacs.d` is not there (as Emacs picks); without one, the data root's `grimacs` folder.
pub fn init_dir() -> InitDir {
    match crate::light::files_reach() {
        Some(r) => init_dir_of(r),
        None => InitDir::Data,
    }
}

/// init_dir for a reach (unit tests hand in one over a scratch folder).
pub fn init_dir_of(r: &dyn FileReach) -> InitDir {
    let dot = format!("{}/.grimacs.d", r.home().trim_end_matches('/'));
    let xdg = format!("{}/grimacs", r.config_home().trim_end_matches('/'));
    if !crate::gfile::exists(&dot) && crate::gfile::is_dir(&xdg) {
        InitDir::Home(xdg)
    } else {
        InitDir::Home(dot)
    }
}

/// The init folder as Grimacs shows it, with its `/`: `~/.grimacs.d/` on a computer, `/grimacs/` elsewhere (dread's
/// convention, the data root as `/`).
pub fn init_dir_shown(dir: &InitDir) -> String {
    match (dir, crate::light::files_reach()) {
        (InitDir::Home(d), Some(r)) => format!("{}/", crate::gfile::abbreviate(d, r)),
        (InitDir::Home(d), None) => format!("{d}/"),
        (InitDir::Data, _) => "/grimacs/".to_string(),
    }
}

/// The path of `name` in the init folder, as it is read: on a computer, the real path, which must be inside the
/// folder's real path; elsewhere, roam.rs's config_abs_of. None when it may not be read.
pub fn init_path(dir: &InitDir, name: &str) -> Option<String> {
    match dir {
        InitDir::Data => crate::roam::config_abs_of(name),
        InitDir::Home(d) => {
            if name.is_empty() || name.starts_with('/') || name.contains('\\') || name.chars().any(char::is_control) {
                return None;
            }
            let r = crate::light::files_reach()?;
            let joined = format!("{}/{name}", d.trim_end_matches('/'));
            let folder = r.canonical(d).unwrap_or_else(|| d.trim_end_matches('/').to_string());
            // (a file not there yet is named as it would be; one that is there by its real path, links resolved)
            let real = r.canonical(&joined).unwrap_or(joined);
            let inside = crate::gfile::strip_folder(&real, &folder, r.fold_case()).is_some_and(|rest| !rest.is_empty() && !rest.split('/').any(|p| p == ".."));
            inside.then_some(real)
        }
    }
}

/// What reading an init-folder file gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadFail {
    /// not there
    Missing,
    /// outside the folder, a link where none may be, or no regular file
    NotAllowed,
    /// past FILE_MAX
    TooBig,
    /// not UTF-8
    NotText,
}

/// A file of the init folder as read: its text, its real path and its stamp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitText {
    pub text: String,
    pub real: String,
    pub stamp: (u64, i128, u64),
}

/// The one read of the init folder's files: `name` resolved by init_path, opened, at most FILE_MAX bytes read, the
/// text UTF-8. Grimacs reads no other file for its init file.
pub fn init_read(dir: &InitDir, name: &str) -> Result<InitText, ReadFail> {
    use std::io::Read as _;
    let real = init_path(dir, name).ok_or(ReadFail::NotAllowed)?;
    let file = match std::fs::File::open(&real) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(ReadFail::Missing),
        Err(_) => return Err(ReadFail::NotAllowed),
    };
    let meta = file.metadata().map_err(|_| ReadFail::NotAllowed)?;
    if !meta.is_file() {
        return Err(ReadFail::NotAllowed);
    }
    if meta.len() > FILE_MAX as u64 {
        return Err(ReadFail::TooBig);
    }
    let mut bytes = Vec::new();
    file.take(FILE_MAX as u64 + 1).read_to_end(&mut bytes).map_err(|_| ReadFail::NotAllowed)?;
    if bytes.len() > FILE_MAX {
        return Err(ReadFail::TooBig);
    }
    let text = String::from_utf8(bytes).map_err(|_| ReadFail::NotText)?;
    let stamp = crate::gfile::stamp(&real);
    Ok(InitText { text, real, stamp })
}

// ---- the notes folder on a computer (#565) ----

/// org-roam's own default for org-roam-directory, used when the init file names none and it is a folder.
pub const ORG_ROAM_DEFAULT: &str = "~/org-roam";

/// The notes folder for this run, from the init file as it is on disk (roam.rs's roam_dir_chosen calls it once):
/// its org-roam-directory when that names a folder roam.rs's roam_dir_of takes; with none, org-roam's default when that is a
/// folder; else None (Grimoire's own Notes). An org-roam-directory Grimacs cannot use gives None, not the default.
pub fn notes_folder_of_init(r: &'static dyn FileReach) -> Option<String> {
    let cfg = load(&Env::now(), None);
    match cfg.vars.roam_dir.as_deref() {
        Some(typed) => crate::roam::roam_dir_of(typed, r).ok(),
        None => crate::roam::roam_dir_of(ORG_ROAM_DEFAULT, r).ok(),
    }
}

// ---- the config ----

/// What the forms are applied in: the machine's facts, fixed for one load.
#[derive(Clone, Debug, Default)]
pub struct Env {
    /// a files reach is there (a computer)
    pub computer: bool,
    /// Emacs's system-type: "darwin", "gnu/linux", "windows-nt"
    pub system_type: &'static str,
    pub dir: InitDir,
    /// the init folder, and Notes, as Grimacs shows them (each ending in `/`)
    pub dir_shown: String,
    pub notes_shown: String,
}

impl Env {
    /// The machine's facts now.
    pub fn now() -> Env {
        let dir = init_dir();
        let reach = crate::light::files_reach();
        let notes = crate::roam::roam_dir();
        let notes_shown = match reach {
            Some(r) => format!("{}/", crate::gfile::abbreviate(&r.canonical(&notes).unwrap_or(notes), r)),
            None => "/notes/".to_string(),
        };
        Env { computer: reach.is_some(), system_type: crate::light::sys_system_type(), dir_shown: init_dir_shown(&dir), dir, notes_shown }
    }

    /// The init file as Grimacs shows it (`~/.grimacs.d/init.el`, `/grimacs/init.el`).
    pub fn init_shown(&self) -> String {
        format!("{}init.el", self.dir_shown)
    }
}

/// A value of a variable or a step's argument.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Nil,
    T,
    Int(i64),
    Float(f64),
    Str(String),
    Sym(String),
    /// quoted data: a list or a vector
    Data(Sexp),
}

impl Val {
    /// As C-h v and the echo print it.
    pub fn print(&self) -> String {
        match self {
            Val::Nil => "nil".into(),
            Val::T => "t".into(),
            Val::Int(n) => n.to_string(),
            Val::Float(f) => crate::grimacsread::float_text(*f),
            Val::Str(s) => Sexp::Str(0, s.clone()).print(200),
            Val::Sym(s) => s.clone(),
            Val::Data(x) => x.print(200),
        }
    }

    fn truthy(&self) -> bool {
        !matches!(self, Val::Nil)
    }

    fn num(&self) -> Option<f64> {
        match self {
            Val::Int(n) => Some(*n as f64),
            Val::Float(f) => Some(*f),
            _ => None,
        }
    }
}

/// Evil's state a map is for; Emacs: an ordinary keymap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Emacs,
    Normal,
    Insert,
    Visual,
    /// normal and visual
    Motion,
}

/// The buffers a map is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Global,
    Text,
    Org,
    Markdown,
    ELisp,
    Fundamental,
    Dired,
    Dashboard,
    Minibuffer,
}

impl Mode {
    /// The mode's maps, its own first, then its parent's (Org and Markdown are text modes).
    fn chain(self) -> &'static [Mode] {
        match self {
            Mode::Org => &[Mode::Org, Mode::Text],
            Mode::Markdown => &[Mode::Markdown, Mode::Text],
            Mode::Text => &[Mode::Text],
            Mode::ELisp => &[Mode::ELisp],
            Mode::Dired => &[Mode::Dired],
            Mode::Dashboard => &[Mode::Dashboard],
            Mode::Minibuffer => &[Mode::Minibuffer],
            Mode::Global | Mode::Fundamental => &[],
        }
    }
}

/// A map: its evil state and its mode.
pub type MapKey = (State, Mode);

/// The maps by their Emacs names.
const MAPS: &[(&str, MapKey)] = &[
    ("dashboard-mode-map", (State::Emacs, Mode::Dashboard)),
    ("dired-mode-map", (State::Emacs, Mode::Dired)),
    ("dread-mode-map", (State::Emacs, Mode::Dired)),
    ("emacs-lisp-mode-map", (State::Emacs, Mode::ELisp)),
    ("evil-insert-state-map", (State::Insert, Mode::Global)),
    ("evil-motion-state-map", (State::Motion, Mode::Global)),
    ("evil-normal-state-map", (State::Normal, Mode::Global)),
    ("evil-visual-state-map", (State::Visual, Mode::Global)),
    ("global-map", (State::Emacs, Mode::Global)),
    ("markdown-mode-map", (State::Emacs, Mode::Markdown)),
    ("org-mode-map", (State::Emacs, Mode::Org)),
    ("text-mode-map", (State::Emacs, Mode::Text)),
];

/// Keys bound per mode by Grimacs itself (level 5): C-c C-e evaluates an Emacs-Lisp buffer and exports an Org one.
pub const MODE_KEYS: &[(Mode, &str, Cmd)] = &[(Mode::ELisp, "C-c C-e", Cmd::EvalBuffer), (Mode::Org, "C-c C-e", Cmd::Export)];

/// Where a key is looked up: the evil state (Emacs while evil mode is off) and the buffer's mode; `lead`, evil's
/// state as evil-set-leader names it (one of the LEAD_ bits; 0 with evil mode off), for the leader key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ctx {
    pub state: State,
    pub mode: Mode,
    pub lead: u8,
}

/// The evil states a leader key works in (evil-set-leader's STATE), as bits: `motion` is normal and visual, as
/// Evil's motion map is under both; `nil` is all of them.
pub const LEAD_NORMAL: u8 = 1;
pub const LEAD_VISUAL: u8 = 2;
pub const LEAD_INSERT: u8 = 4;
pub const LEAD_REPLACE: u8 = 8;
pub const LEAD_EMACS: u8 = 16;
pub const LEAD_ALL: u8 = 31;

/// `<leader>` in a key sequence as the tables keep it (kbd's `<leader>`): a key no keyboard types. The leader key
/// typed where evil-set-leader set it is looked up as it (leader_seq).
pub const LEADER_KEY: &str = "<leader>";

/// What a key runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    Cmd(Cmd),
    /// a command of the user's (Config.cmds)
    User(u16),
    /// a keyboard macro (Config.macros)
    Macro(u16),
    /// nil: nothing
    Unbound,
}

/// Where a definition was made: the file's index in Config.files, and its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Src {
    pub file: u8,
    pub line: u32,
}

/// One binding.
#[derive(Clone, Debug, PartialEq)]
pub struct Bind {
    pub map: MapKey,
    pub keys: String,
    pub to: Binding,
    pub src: Src,
}

/// One step of a command of the user's (design 4.6.C).
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// a built-in command, run N times
    Cmd(Cmd, u16),
    /// a command of the user's
    User(u16),
    /// a name not resolved yet (load only; compile makes it Cmd or User)
    Call(String),
    /// a keyboard macro played
    Keys(u16),
    Insert(Vec<Sexp>),
    FindFile(Sexp),
    Dired(Sexp),
    SwitchTo(Sexp),
    Bookmark(Sexp),
    Message(Sexp, Vec<Sexp>),
    /// `(setq VAR VALUE)` at run time
    Set(String, Sexp),
    /// `(MODE ARG)` at run time: Some(on), or None to toggle
    Mode(String, Option<bool>),
    GotoMin,
    GotoMax,
}

/// A command of the user's: a defun, a defalias, a keyboard macro's name, or a lambda.
#[derive(Clone, Debug, PartialEq)]
pub struct UserCmd {
    pub name: String,
    pub doc: String,
    pub interactive: bool,
    pub src: Src,
    pub body: Vec<Step>,
    /// a step that names nothing Grimacs runs: it defines nothing (compile)
    pub broken: bool,
}

/// One function a hook runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Cmd(Cmd),
    User(u16),
}

/// One line of `*Warnings*`: an error (a form Grimacs knows, written wrong; echoed) or a note (something Grimacs
/// does not have; skipped).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub file: String,
    pub line: u32,
    pub error: bool,
    pub text: String,
}

/// A file a load read: its name in the folder, its real path and its stamp.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub name: String,
    pub real: String,
    pub stamp: (u64, i128, u64),
}

/// The buffer shown at the first open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Initial {
    #[default]
    Dashboard,
    Scratch,
    Path(String),
}

/// What Command is on a Mac keyboard (system-type darwin).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CmdMod {
    #[default]
    Super,
    Control,
    Meta,
}

/// The variables of design 4.6.A, typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Vars {
    /// None: the init file says nothing (grimacs.ini's toggle stands)
    pub evil: Option<bool>,
    pub pretty: Option<bool>,
    pub which_key: bool,
    pub wk_delay_ms: u32,
    pub auto_save_visited: bool,
    pub auto_save_visited_ms: u32,
    pub auto_save_default: bool,
    pub auto_save_timeout_ms: u32,
    pub backups: bool,
    /// backup-directory-alist's DIR, as written
    pub backup_dir: Option<String>,
    /// default-directory, as written (None: `~/`)
    pub default_directory: Option<String>,
    pub initial: Initial,
    pub inhibit_startup: bool,
    pub recentf_max: usize,
    /// fill-paragraph's line length (fill-column, 70 by default)
    pub fill_column: usize,
    /// org-indent in an Org file that says nothing (its `#+STARTUP:`): on unless `(setq org-startup-indented nil)`
    pub startup_indented: bool,
    /// org-blank-before-new-entry: a blank line before M-RET's new heading and item (#570; Grimacs's default: always
    /// before an item, `auto` before a heading)
    pub new_entry_blank: NewEntryBlank,
    pub short_answers: bool,
    pub command_mod: CmdMod,
    /// grimacs-file-reach 'notes
    pub notes_only: bool,
    /// org-roam-dailies-directory, without its last `/`
    pub dailies_dir: String,
    /// org-roam-directory as the init file writes it, on a computer (#565): the next run's notes folder
    pub roam_dir: Option<String>,
    /// org-roam-mode-sections: the *org-roam* buffer's sections, in order (#612)
    pub roam_sections: Vec<RoamSection>,
    /// org-roam-extract-new-file-path: the path org-roam-extract-subtree offers, in Notes (#612)
    pub extract_path: String,
    /// evil-collection's keys in the *org-roam* buffer (#612)
    pub evil_collection: EvilCollection,
    pub full_name: String,
    pub mail: String,
    /// evil-set-leader's keys: the states (LEAD_ bits) and the key (one chord); none at first, as in Evil
    pub leader: Vec<(u8, String)>,
    /// Evil's evil-want-C-u-scroll (C-u scrolls up; nil: universal-argument), evil-want-Y-yank-to-eol (Y to the
    /// line's end; nil: the line), evil-want-C-i-jump (C-i and TAB jump forward), evil-want-C-u-delete (C-u in
    /// insert state deletes back to the indentation), evil-want-C-d-scroll (C-d scrolls down; nil: Emacs's C-d),
    /// evil-want-C-w-delete (C-w in insert state deletes a word; nil: the window map) and evil-shift-width, at
    /// Evil's defaults
    pub evil_c_u_scroll: bool,
    pub evil_y_eol: bool,
    pub evil_c_i_jump: bool,
    pub evil_c_u_delete: bool,
    pub evil_c_d_scroll: bool,
    pub evil_c_w_delete: bool,
    pub evil_shift_width: usize,
    /// org-roam-node-display-template (#610)
    pub node_template: crate::roamdisplay::NodeTemplate,
    /// org-roam-link-auto-replace: a save makes roam: links id: links (#610)
    pub link_auto_replace: bool,
    /// global-corfu-mode (or corfu-mode): completion-at-point's candidates in corfu's popup at the caret (#610)
    pub corfu: bool,
    /// corfu-auto, corfu-auto-prefix and corfu-auto-delay: the popup opens by itself after that many characters
    /// once typing pauses that long
    pub corfu_auto: bool,
    pub corfu_auto_prefix: usize,
    pub corfu_auto_delay_ms: u32,
    /// org-roam-completion-everywhere: the word at the caret completes to a link
    pub completion_everywhere: bool,
    /// org-roam-capture-templates and org-roam-dailies-capture-templates (#611): None while the init file sets
    /// none (or nil), Grimacs's own templates then standing (docs/GRIMACS.md 4.5)
    pub capture_templates: Option<Vec<crate::grimacscapture::CapTemplate>>,
    pub dailies_templates: Option<Vec<crate::grimacscapture::CapTemplate>>,
}

/// evil-collection's keys Grimacs has (#612): its magit-section and org-roam modes' normal state keys in the
/// *org-roam* buffer, each on when the init file calls evil-collection-init for it (no argument: for the modes of
/// evil-collection-mode-list, both by default) or its setup function; and the two variables those keys read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvilCollection {
    pub magit_section: bool,
    pub org_roam: bool,
    /// evil-collection-mode-list: whether it holds magit-section, and org-roam
    pub list: (bool, bool),
    /// evil-collection-want-unimpaired-p (t): `[[` and `]]` to the sibling sections, else `[` and `]`
    pub unimpaired: bool,
    /// evil-collection-magit-section-use-z-for-folds (nil): z1 to z4, za, zo, zO, zc, zC and zr, not M-1 to M-4
    pub z_folds: bool,
}

impl Default for EvilCollection {
    fn default() -> Self {
        EvilCollection { magit_section: false, org_roam: false, list: (true, true), unimpaired: true, z_folds: false }
    }
}

/// A section of org-roam-mode-sections that Grimacs's *org-roam* buffer has (grimacsroambuf.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoamSection {
    /// org-roam-backlinks-section; `:unique t`, one entry for each source node
    Backlinks { unique: bool },
    Reflinks,
    Unlinked,
}

/// org-roam-mode-sections' default: backlinks, then reflinks.
pub const ROAM_SECTIONS_DEFAULT: [RoamSection; 2] = [RoamSection::Backlinks { unique: false }, RoamSection::Reflinks];

impl RoamSection {
    /// The section function's name, as org-roam has it.
    pub fn name(self) -> &'static str {
        match self {
            RoamSection::Backlinks { .. } => "org-roam-backlinks-section",
            RoamSection::Reflinks => "org-roam-reflinks-section",
            RoamSection::Unlinked => "org-roam-unlinked-references-section",
        }
    }

    fn of_name(s: &str) -> Option<RoamSection> {
        Some(match s {
            "org-roam-backlinks-section" => RoamSection::Backlinks { unique: false },
            "org-roam-reflinks-section" => RoamSection::Reflinks,
            "org-roam-unlinked-references-section" => RoamSection::Unlinked,
            _ => return None,
        })
    }

    /// One element of the list as an init file writes it: `#'name`, `'name`, `name` in a quoted list, or a list of
    /// the name and its keywords (`(list #'org-roam-backlinks-section :unique t)`). Err with the name Grimacs does
    /// not have.
    fn of_sexp(x: &Sexp) -> Result<Option<RoamSection>, String> {
        let x = x.unquoted();
        if let Some(n) = x.sym() {
            return RoamSection::of_name(n).map(Some).ok_or_else(|| n.to_string());
        }
        let Some(items) = x.items() else { return Ok(None) };
        let items: Vec<&Sexp> = match items.first().and_then(Sexp::sym) {
            Some("list") => items[1..].iter().collect(),
            _ => items.iter().collect(),
        };
        let Some(n) = items.first().map(|y| y.unquoted()).and_then(Sexp::sym) else { return Ok(None) };
        let mut s = RoamSection::of_name(n).ok_or_else(|| n.to_string())?;
        if let RoamSection::Backlinks { unique } = &mut s {
            *unique = items.windows(2).any(|w| w[0].sym() == Some(":unique") && w[1].sym().is_some_and(|v| v != "nil"));
        }
        Ok(Some(s))
    }
}

impl Default for Vars {
    fn default() -> Self {
        Vars {
            evil: None,
            pretty: None,
            which_key: true,
            wk_delay_ms: 1000,
            auto_save_visited: false,
            auto_save_visited_ms: 5000,
            auto_save_default: true,
            auto_save_timeout_ms: crate::grimacscmd::AUTOSAVE_COPY_MS,
            backups: true,
            backup_dir: None,
            default_directory: None,
            initial: Initial::Dashboard,
            inhibit_startup: false,
            recentf_max: 20,
            fill_column: 70,
            startup_indented: true,
            new_entry_blank: NewEntryBlank::default(),
            short_answers: false,
            command_mod: CmdMod::Super,
            notes_only: false,
            dailies_dir: "daily".into(),
            roam_dir: None,
            roam_sections: ROAM_SECTIONS_DEFAULT.to_vec(),
            extract_path: "%<%Y%m%d%H%M%S>-${slug}.org".into(),
            evil_collection: EvilCollection::default(),
            full_name: String::new(),
            mail: String::new(),
            leader: Vec::new(),
            evil_c_u_scroll: false,
            evil_y_eol: false,
            evil_c_i_jump: true,
            evil_c_u_delete: false,
            evil_c_d_scroll: true,
            evil_c_w_delete: true,
            evil_shift_width: 4,
            node_template: Default::default(),
            link_auto_replace: true,
            corfu: false,
            corfu_auto: false,
            corfu_auto_prefix: 3,
            corfu_auto_delay_ms: 200,
            completion_everywhere: false,
            capture_templates: None,
            dailies_templates: None,
        }
    }
}

/// Everything an init file sets, built aside and put in place whole.
#[derive(Clone, Debug, Default)]
pub struct Config {
    pub env: Env,
    pub vars: Vars,
    /// the bindings, one per map and keys (the last made wins)
    pub binds: Vec<Bind>,
    /// [remap CMD] bindings: the command, and what runs in its place
    pub remaps: Vec<(Cmd, Binding, Src)>,
    /// which-key's names: the map, the keys, the label
    pub wk: Vec<(MapKey, String, String)>,
    pub cmds: Vec<UserCmd>,
    /// keyboard macros, as chord names
    pub macros: Vec<Vec<String>>,
    pub hooks: Vec<(HookId, Vec<Run>)>,
    /// auto-mode-alist's entries: a name's ending (lowercase, with its dot) and the mode
    pub modes: Vec<(String, &'static str)>,
    /// the user's own variables (defvar)
    pub uvars: Vec<(String, Val)>,
    pub warnings: Vec<Warning>,
    pub files: Vec<Loaded>,
    /// init.el was there
    pub found: bool,
}

impl Config {
    /// The errors' count.
    pub fn errors(&self) -> usize {
        self.warnings.iter().filter(|w| w.error).count()
    }

    /// The user's command named `name` (the last defined; a broken one is none).
    pub fn cmd(&self, name: &str) -> Option<u16> {
        self.cmds.iter().rposition(|c| c.name == name && !c.broken).map(|i| i as u16)
    }

    /// The functions a hook runs.
    pub fn hook(&self, h: HookId) -> &[Run] {
        self.hooks.iter().find(|(k, _)| *k == h).map_or(&[], |(_, v)| v)
    }

    /// The commands M-x lists of the user's: (name, docstring), each name once.
    pub fn mx(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for c in self.cmds.iter().rev() {
            if c.interactive && !c.broken && c.name != "lambda" && !out.iter().any(|(n, _)| *n == c.name) {
                out.push((c.name.clone(), c.doc.lines().next().unwrap_or("").to_string()));
            }
        }
        out.sort();
        out
    }

    /// The mode auto-mode-alist gives a file's name, if one of its entries matches.
    pub fn mode_by_name(&self, name: &str) -> Option<&'static str> {
        let lower = name.to_ascii_lowercase();
        self.modes.iter().rev().find(|(ext, _)| lower.len() > ext.len() && lower.ends_with(ext.as_str())).map(|(_, m)| *m)
    }

    /// The file a Src names (`init.el` when there is none).
    pub fn file_name(&self, s: Src) -> &str {
        self.files.get(s.file as usize).map_or("init.el", |f| f.name.as_str())
    }
}

// ---- keys as written ----

/// A named key as written inside `<>`, as chord_of names it.
fn named_key(n: &str) -> Option<&'static str> {
    Some(match n {
        "return" => "RET",
        "tab" => "TAB",
        "escape" => "ESC",
        "backspace" => "DEL",
        "delete" | "deletechar" => "<deletechar>",
        "insert" | "insertchar" => "<insert>",
        "up" => "<up>",
        "down" => "<down>",
        "left" => "<left>",
        "right" => "<right>",
        "home" => "<home>",
        "end" => "<end>",
        "prior" => "<prior>",
        "next" => "<next>",
        "backtab" => "<backtab>",
        "f1" => "<f1>",
        "f2" => "<f2>",
        "f3" => "<f3>",
        "f4" => "<f4>",
        "f5" => "<f5>",
        "f6" => "<f6>",
        "f7" => "<f7>",
        "f8" => "<f8>",
        "f9" => "<f9>",
        "f10" => "<f10>",
        "f11" => "<f11>",
        "f12" => "<f12>",
        _ => return None,
    })
}

/// One chord as chord_of names it, from its modifiers and its key (a character, or a name from named_key or
/// `RET TAB SPC DEL ESC`): Ctrl, Alt and Super before Shift, `C-S-a` for Ctrl with `A`.
fn chord(ctrl: bool, alt: bool, sup: bool, shift: bool, key: &str) -> String {
    let pre = match (ctrl, alt, sup) {
        (true, true, true) => "C-M-s-",
        (true, true, false) => "C-M-",
        (true, false, true) => "C-s-",
        (false, true, true) => "M-s-",
        (false, false, true) => "s-",
        (true, false, false) => "C-",
        (false, true, false) => "M-",
        _ => "",
    };
    let mut chars = key.chars();
    let one = match (chars.next(), chars.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    };
    match one {
        Some(c) if c.is_ascii_alphabetic() => {
            let up = c.is_ascii_uppercase() || shift;
            if pre.is_empty() {
                if up { c.to_ascii_uppercase().to_string() } else { c.to_string() }
            } else if up {
                format!("{pre}S-{}", c.to_ascii_lowercase())
            } else {
                format!("{pre}{c}")
            }
        }
        Some(c) => format!("{pre}{}{c}", if shift { "S-" } else { "" }),
        None if key == "TAB" && shift && pre.is_empty() => "<backtab>".into(),
        None => format!("{pre}{}{key}", if shift && key != "SPC" { "S-" } else { "" }),
    }
}

/// Whether a chord can reach Grimacs: chord_of never names Ctrl with Alt (AltGr, which types), nor F11 and F12.
fn typeable(ch: &str) -> bool {
    !ch.contains("C-M-") && !ch.ends_with("<f11>") && !ch.ends_with("<f12>")
}

/// A key sequence in kbd's syntax (key-valid-p's too): words separated by spaces, each modifiers (`C- M- S- s-`)
/// and a key (a character, `RET TAB SPC DEL ESC`, or `<name>`); a word of several characters and no modifier is
/// those characters; `<leader>` is the leader (LEADER_KEY: the key evil-set-leader names, as the keys are typed)
/// where `leader`. Err: the word that is no key.
pub fn kbd(text: &str, leader: bool) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        let mut w = word;
        if let Some(rest) = w.strip_prefix("<leader>") {
            if !leader {
                return Err(word.to_string());
            }
            out.push(LEADER_KEY.to_string());
            if rest.is_empty() {
                continue;
            }
            w = rest;
            out.extend(w.chars().map(|c| chord(false, false, false, false, &c.to_string())));
            continue;
        }
        let (mut ctrl, mut alt, mut sup, mut shift) = (false, false, false, false);
        loop {
            let b = w.as_bytes();
            if b.len() > 2 && b[1] == b'-' {
                match b[0] {
                    b'C' => ctrl = true,
                    b'M' => alt = true,
                    b's' => sup = true,
                    b'S' => shift = true,
                    // (Alt and Hyper as Emacs names them apart from Meta: no key here has them)
                    b'A' | b'H' => return Err(word.to_string()),
                    _ => break,
                }
                w = &w[2..];
            } else {
                break;
            }
        }
        let mods = ctrl || alt || sup || shift;
        let key = if let Some(n) = w.strip_prefix('<').and_then(|n| n.strip_suffix('>')) {
            named_key(n).ok_or_else(|| word.to_string())?.to_string()
        } else if matches!(w, "RET" | "TAB" | "SPC" | "DEL" | "ESC") {
            w.to_string()
        } else if w.chars().count() == 1 {
            w.to_string()
        } else if !mods && !w.is_empty() {
            // (kbd: a word of several characters is those keys)
            out.extend(w.chars().map(|c| chord(false, false, false, false, &c.to_string())));
            continue;
        } else {
            return Err(word.to_string());
        };
        // (a named key given in <>: <return> is RET, its chord as chord_of has it)
        let key = key.as_str();
        if key.starts_with('<') && key != "<backtab>" && !mods {
            out.push(key.to_string());
        } else {
            out.push(chord(ctrl, alt, sup, shift, key));
        }
    }
    if out.is_empty() {
        return Err(text.to_string());
    }
    Ok(out)
}

/// A key as an old-style string has it, one character a key: control characters as `C-x` (TAB, RET, ESC, DEL and
/// SPC by their names), ESC before a character as `M-x`.
fn string_keys(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut meta = false;
    for c in s.chars() {
        let n = c as u32;
        if n == 27 && !meta {
            meta = true;
            continue;
        }
        let k = match n {
            9 => "TAB".to_string(),
            13 => "RET".to_string(),
            27 => "ESC".to_string(),
            32 => "SPC".to_string(),
            127 => "DEL".to_string(),
            1..=26 => chord(true, false, false, false, &char::from_u32(n + 96).unwrap_or('?').to_string()),
            28..=31 => chord(true, false, false, false, &char::from_u32(n + 64).unwrap_or('?').to_string()),
            0 => return Err(s.to_string()),
            _ => c.to_string(),
        };
        if meta {
            meta = false;
            out.push(match k.strip_prefix("C-") {
                Some(rest) => format!("C-M-{rest}"),
                None => format!("M-{k}"),
            });
        } else {
            out.push(k);
        }
    }
    if meta {
        out.push("ESC".into());
    }
    if out.is_empty() {
        return Err(s.to_string());
    }
    Ok(out)
}

/// A character's code (with Emacs's modifier bits) as a chord.
fn char_key(n: i64) -> Option<String> {
    let base = (n & 0x3f_ffff) as u32;
    let (alt, sup, shift, ctl) = (n & (1 << 27) != 0, n & (1 << 23) != 0, n & (1 << 25) != 0, n & (1 << 26) != 0);
    let (ctrl, key) = match base {
        9 => (false, "TAB".to_string()),
        13 => (false, "RET".to_string()),
        27 => (false, "ESC".to_string()),
        32 => (false, "SPC".to_string()),
        127 => (false, "DEL".to_string()),
        1..=26 => (true, char::from_u32(base + 96)?.to_string()),
        28..=31 => (true, char::from_u32(base + 64)?.to_string()),
        0 => return None,
        _ => (ctl, char::from_u32(base)?.to_string()),
    };
    Some(chord(ctrl, alt, sup, shift, &key))
}

/// A key as a vector has it: symbols as named keys (`[f5]`), characters (`[?\C-c ?t]`).
fn vector_keys(v: &[Sexp]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for x in v {
        match x {
            Sexp::Sym(_, s) => {
                let k = named_key(s).map(str::to_string).or_else(|| kbd(s, false).ok().filter(|k| k.len() == 1).map(|mut k| k.remove(0)));
                out.push(k.ok_or_else(|| s.clone())?);
            }
            Sexp::Char(_, n) | Sexp::Int(_, n) => out.push(char_key(*n).ok_or_else(|| x.print(40))?),
            _ => return Err(x.print(40)),
        }
    }
    if out.is_empty() {
        return Err("[]".into());
    }
    Ok(out)
}

// ---- loading ----

/// An error of a form: its line and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warn {
    pub line: u32,
    pub text: String,
}

type R<T = ()> = Result<T, Warn>;

fn warn(line: u32, text: String) -> Warn {
    Warn { line, text }
}

/// How the binding a form names is written: a key string in kbd's syntax (keymap-set) or as an old-style string
/// (define-key).
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyStyle {
    Kbd,
    Raw,
}

/// A binding as a form names it, before the names are known.
#[derive(Clone, Debug)]
enum Def {
    Name(String),
    Macro(Vec<String>),
    Lambda(UserCmd),
    Nil,
}

/// What a load has made so far, before compile.
#[derive(Clone, Default)]
struct Draft {
    /// (map or None for a remap's, keys or the remapped command's name, what it runs, where)
    binds: Vec<(Option<MapKey>, String, Def, Src)>,
    remaps: Vec<(Cmd, Def, Src)>,
    wk: Vec<(MapKey, String, String)>,
    cmds: Vec<UserCmd>,
    macros: Vec<Vec<String>>,
    /// (hook, the function's name or a lambda's index in cmds, added or removed, where)
    hooks: Vec<(HookId, Def, bool, Src)>,
    modes: Vec<(String, &'static str)>,
    uvars: Vec<(String, Val)>,
}

/// A form's undo point: the variables as they were, every list's length and the user variables' bytes.
struct Mark {
    vars: Vars,
    lens: [usize; 9],
    ubytes: usize,
}

/// The loader: the config being made, the file being read, the warnings so far.
struct Ld<'e> {
    env: &'e Env,
    vars: Vars,
    d: Draft,
    files: Vec<Loaded>,
    file: u8,
    bytes: usize,
    warnings: Vec<Warning>,
    /// the limits and the names already said (each once)
    said: Vec<String>,
    /// loads inside loads
    depth: u32,
    /// the commands whose definition was an error (a key bound to one makes no second error)
    failed: Vec<String>,
    /// the bytes the user variables hold (uvar_push)
    ubytes: usize,
}

/// The init file read and applied over the defaults: `text` in place of init.el's own (eval-buffer of its buffer),
/// or None to read it. Never fails: what cannot be read or applied is a warning.
pub fn load(env: &Env, text: Option<&str>) -> Config {
    let mut ld = Ld { env, vars: Vars::default(), d: Draft::default(), files: Vec::new(), file: 0, bytes: 0, warnings: Vec::new(), said: Vec::new(), depth: 0, failed: Vec::new(), ubytes: 0 };
    let found = match text {
        Some(t) => {
            let real = init_path(&env.dir, "init.el").unwrap_or_default();
            let stamp = crate::gfile::stamp(&real);
            ld.run_file("init.el", real, stamp, t);
            true
        }
        None => match init_read(&env.dir, "init.el") {
            Ok(t) => {
                ld.run_file("init.el", t.real, t.stamp, &t.text);
                true
            }
            Err(ReadFail::Missing) => false,
            Err(e) => {
                ld.read_fail("init.el", 0, &e);
                false
            }
        },
    };
    let mut cfg = ld.compile();
    cfg.found = found;
    cfg
}

/// Forms applied on top of `base` (C-x C-e, M-:, eval-buffer of another Emacs-Lisp buffer): the config they give,
/// and the warnings they made (also in the config's own list).
pub fn load_on_top(base: &Config, file: &str, text: &str) -> (Config, Vec<Warning>) {
    let mut ld = Ld::from_config(base);
    ld.file = ld.files.len().min(u8::MAX as usize) as u8;
    ld.files.push(Loaded { name: file.to_string(), ..Default::default() });
    let before = ld.warnings.len();
    let (forms, errs) = read_all(text);
    ld.read_errors(&errs);
    for (x, _) in &forms {
        ld.top(x);
    }
    let new: Vec<Warning> = ld.warnings[before..].to_vec();
    let mut cfg = ld.compile();
    cfg.files.pop();
    cfg.found = base.found;
    (cfg, new)
}

impl<'e> Ld<'e> {
    /// A loader that goes on from a config already made (its draft rebuilt from it).
    fn from_config(base: &'e Config) -> Ld<'e> {
        let mut d = Draft::default();
        for b in &base.binds {
            d.binds.push((Some(b.map), b.keys.clone(), def_of(&b.to, base), b.src));
        }
        for (c, to, src) in &base.remaps {
            d.remaps.push((*c, def_of(to, base), *src));
        }
        d.wk = base.wk.clone();
        d.cmds = base.cmds.clone();
        d.macros = base.macros.clone();
        for (h, runs) in &base.hooks {
            for r in runs {
                let def = match r {
                    Run::Cmd(c) => Def::Name(cmd_name(*c).to_string()),
                    Run::User(i) => Def::Name(base.cmds[*i as usize].name.clone()),
                };
                d.hooks.push((*h, def, true, Src::default()));
            }
        }
        d.modes = base.modes.clone();
        d.uvars = base.uvars.clone();
        let ubytes = d.uvars.iter().map(|(n, v)| n.len() + if let Val::Str(s) = v { s.len() } else { 8 }).sum();
        Ld { env: &base.env, vars: base.vars.clone(), d, files: base.files.clone(), file: 0, bytes: 0, warnings: base.warnings.clone(), said: Vec::new(), depth: 0, failed: Vec::new(), ubytes }
    }

    fn src(&self, line: u32) -> Src {
        Src { file: self.file, line }
    }

    fn file_name(&self) -> String {
        self.files.get(self.file as usize).map_or_else(|| "init.el".to_string(), |f| f.name.clone())
    }

    fn error(&mut self, w: Warn) {
        let file = self.file_name();
        self.warnings.push(Warning { file, line: w.line, error: true, text: w.text });
    }

    /// A note, once per text.
    fn note(&mut self, line: u32, text: String) {
        if self.said.contains(&text) {
            return;
        }
        self.said.push(text.clone());
        let file = self.file_name();
        self.warnings.push(Warning { file, line, error: false, text });
    }

    /// `Not in Grimacs: NAME`, once per name.
    fn not_here(&mut self, line: u32, name: &str) {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a Lisp name (a function, a variable or a key) the
        // init file uses that Grimacs does not have; it was skipped. Keep %s as it is.
        let t = cformat!(tr("Not in Grimacs: %s"), name);
        self.note(line, t);
    }

    /// A limit reached: one error, the first time.
    fn limit(&mut self, line: u32, what: &str) -> Warn {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: one of the init file's limits was reached and what is
        // past it is skipped; %s says which (English: "1000 key bindings").
        let t = cformat!(tr("Limit reached: %s"), what);
        if self.said.contains(&t) {
            // (said once: the form is skipped without another line)
            return Warn { line: 0, text: String::new() };
        }
        self.said.push(t.clone());
        warn(line, t)
    }

    fn mark(&self) -> Mark {
        let d = &self.d;
        Mark { vars: self.vars.clone(), lens: [d.binds.len(), d.remaps.len(), d.wk.len(), d.cmds.len(), d.macros.len(), d.hooks.len(), d.modes.len(), d.uvars.len(), self.files.len()], ubytes: self.ubytes }
    }

    fn undo(&mut self, m: Mark) {
        self.vars = m.vars;
        self.ubytes = m.ubytes;
        let d = &mut self.d;
        d.binds.truncate(m.lens[0]);
        d.remaps.truncate(m.lens[1]);
        d.wk.truncate(m.lens[2]);
        d.cmds.truncate(m.lens[3]);
        d.macros.truncate(m.lens[4]);
        d.hooks.truncate(m.lens[5]);
        d.modes.truncate(m.lens[6]);
        d.uvars.truncate(m.lens[7]);
        // (a load inside the form stays counted, so its bounds hold)
        let _ = m.lens[8];
    }

    /// A file's text read and its forms applied, one top-level form at a time.
    fn run_file(&mut self, name: &str, real: String, stamp: (u64, i128, u64), text: &str) {
        let prev = self.file;
        self.file = self.files.len().min(u8::MAX as usize) as u8;
        self.files.push(Loaded { name: name.to_string(), real, stamp });
        self.bytes += text.len();
        let (forms, errs) = read_all(text);
        self.read_errors(&errs);
        for (x, _) in &forms {
            self.top(x);
        }
        self.file = prev;
    }

    fn read_errors(&mut self, errs: &[crate::grimacsread::ReadErr]) {
        for e in errs {
            let text = match e.kind {
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: a list in the init file is not closed (or a
                // `)` is too many); reading goes on at the line %d gives (a number).
                ReadErrKind::Unbalanced => cformat!(tr("Unbalanced parentheses: skipped to line %d"), e.resume),
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: a string in the init file has no closing `"`;
                // reading goes on at the line %d gives (a number).
                ReadErrKind::StringOpen => cformat!(tr("String not closed: skipped to line %d"), e.resume),
                ReadErrKind::Limit(l) => {
                    let w = self.limit(e.line, l.what());
                    if w.text.is_empty() {
                        continue;
                    }
                    w.text
                }
            };
            self.error(warn(e.line, text));
        }
        let _ = Limit::Forms;
    }

    fn read_fail(&mut self, name: &str, line: u32, e: &ReadFail) {
        let shown = format!("{}{name}", self.env.dir_shown);
        let text = match e {
            ReadFail::TooBig => self.limit(line, "256 KiB in a file").text,
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: `load` names a file Grimacs may not read (outside the
            // init folder, missing, a link, or not text); %s is its path. Keep %s as it is.
            _ => cformat!(tr("Not a file Grimacs can load: %s"), &shown),
        };
        if !text.is_empty() {
            self.error(warn(line, text));
        }
    }

    /// One top-level form, applied whole or skipped whole.
    fn top(&mut self, x: &Sexp) {
        self.one(x, true);
    }

    /// One form applied whole or skipped whole: on a mistake, what it did is undone and the mistake listed.
    fn one(&mut self, x: &Sexp, top: bool) {
        let m = self.mark();
        if let Err(w) = self.form(x, top) {
            self.undo(m);
            if matches!(x.head(), Some("defun" | "defalias" | "fset")) {
                if let Some(n) = x.items().and_then(|v| v.get(1)).map(Sexp::unquoted).and_then(Sexp::sym) {
                    self.failed.push(n.to_string());
                }
            }
            if !w.text.is_empty() {
                self.error(w);
            }
        }
    }

    /// The forms of a body (progn's, when's, with-eval-after-load's, a use-package's :init and :config), in order,
    /// each applied whole or skipped whole on its own: one mistake skips that form only, the forms before it stay
    /// applied (as in Emacs) and the ones after it still apply.
    fn forms(&mut self, xs: &[Sexp]) -> R {
        for x in xs {
            self.one(x, false);
        }
        Ok(())
    }

    /// One part of a form (a use-package keyword's, one :bind pair, one :custom entry) applied whole or skipped whole
    /// on its own, as forms() applies a body's forms.
    fn part(&mut self, f: impl FnOnce(&mut Self) -> R) {
        let m = self.mark();
        if let Err(w) = f(self) {
            self.undo(m);
            if !w.text.is_empty() {
                self.error(w);
            }
        }
    }

    /// One form.
    fn form(&mut self, x: &Sexp, top: bool) -> R {
        let line = x.line();
        let Some(items) = x.items() else {
            // (an atom or quoted data at the top does nothing, as in Emacs)
            return Ok(());
        };
        let Some(head) = items.first().and_then(Sexp::sym) else {
            return Ok(());
        };
        let args = &items[1..];
        match head {
            "setq" | "setq-default" | "setopt" => {
                let mut k = 0;
                while k < args.len() {
                    let name = args[k].sym().ok_or_else(|| self.wants_symbol(line, head))?.to_string();
                    let nil = Sexp::Sym(line, "nil".into());
                    let v = args.get(k + 1).unwrap_or(&nil);
                    self.set(&name, v, line)?;
                    k += 2;
                }
                Ok(())
            }
            "customize-set-variable" | "set" | "set-default" => {
                let name = args.first().map(Sexp::unquoted).and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, head))?.to_string();
                let nil = Sexp::Sym(line, "nil".into());
                self.set(&name, args.get(1).unwrap_or(&nil), line)
            }
            "custom-set-variables" => {
                for a in args {
                    let entry = a.unquoted().items().ok_or_else(|| self.wants_list(line, head))?;
                    let name = entry.first().and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, head))?.to_string();
                    let nil = Sexp::Sym(line, "nil".into());
                    self.set(&name, entry.get(1).unwrap_or(&nil), line)?;
                }
                Ok(())
            }
            "defvar" | "defconst" | "defcustom" | "defvar-local" => self.defvar(head, args, line),
            "add-to-list" => self.add_to_list(args, line),
            "evil-mode" | "which-key-mode" | "org-pretty" | "auto-save-visited-mode" | "global-corfu-mode" | "corfu-mode" => {
                let on = self.mode_arg(args.first(), line)?;
                self.set_mode(head, on)
            }
            // (a buffer's own mode, and no buffer while the file loads: taken quietly; a hook or org-startup-indented
            // sets it for the Org files visited)
            "org-indent-mode" => self.mode_arg(args.first(), line).map(|_| ()),
            "keymap-global-set" | "global-set-key" => {
                let style = if head == "keymap-global-set" { KeyStyle::Kbd } else { KeyStyle::Raw };
                let (key, def) = (args.first(), args.get(1));
                self.bind_form((State::Emacs, Mode::Global), key, def, style, line)
            }
            "keymap-global-unset" | "global-unset-key" => {
                let style = if head == "keymap-global-unset" { KeyStyle::Kbd } else { KeyStyle::Raw };
                let nil = Sexp::Sym(line, "nil".into());
                self.bind_form((State::Emacs, Mode::Global), args.first(), Some(&nil), style, line)
            }
            "keymap-set" | "define-key" => {
                let map = self.map_of(args.first(), line)?;
                let style = if head == "keymap-set" { KeyStyle::Kbd } else { KeyStyle::Raw };
                let Some(map) = map else { return Ok(()) };
                self.bind_form(map, args.get(1), args.get(2), style, line)
            }
            "keymap-unset" => {
                let map = self.map_of(args.first(), line)?;
                let nil = Sexp::Sym(line, "nil".into());
                let Some(map) = map else { return Ok(()) };
                self.bind_form(map, args.get(1), Some(&nil), KeyStyle::Kbd, line)
            }
            "evil-define-key" | "evil-define-key*" => self.evil_define_key(args, line),
            "evil-global-set-key" => {
                let states = self.states_of(args.first(), line)?;
                for s in states {
                    self.bind_form((s, Mode::Global), args.get(1), args.get(2), KeyStyle::Raw, line)?;
                }
                Ok(())
            }
            "which-key-add-key-based-replacements" => self.wk_labels((State::Emacs, Mode::Global), args, line),
            "which-key-add-keymap-based-replacements" => {
                let map = self.map_of(args.first(), line)?;
                let Some(map) = map else { return Ok(()) };
                self.wk_labels(map, &args[1.min(args.len())..], line)
            }
            "which-key-add-major-mode-key-based-replacements" => {
                let mode = args.first().map(Sexp::unquoted).and_then(Sexp::sym).and_then(mode_by_major).ok_or_else(|| self.wants_symbol(line, head))?;
                self.wk_labels((State::Emacs, mode), &args[1.min(args.len())..], line)
            }
            "defun" => self.defun(args, line),
            "defalias" | "fset" => self.defalias(args, line),
            "add-hook" | "remove-hook" => self.hook_form(head == "add-hook", args, line),
            "progn" => self.forms(args),
            "when" | "unless" => {
                let c = self.cond(args.first().ok_or_else(|| self.bad_cond(line, x))?)?;
                if c == (head == "when") {
                    self.forms(&args[1..])?;
                }
                Ok(())
            }
            "if" => {
                let c = self.cond(args.first().ok_or_else(|| self.bad_cond(line, x))?)?;
                if c {
                    if let Some(t) = args.get(1) {
                        self.form(t, false)?;
                    }
                } else if args.len() > 2 {
                    self.forms(&args[2..])?;
                }
                Ok(())
            }
            "cond" => {
                for clause in args {
                    let c = clause.items().ok_or_else(|| self.bad_cond(line, clause))?;
                    let Some(test) = c.first() else { continue };
                    if self.cond(test)? {
                        return self.forms(&c[1..]);
                    }
                }
                Ok(())
            }
            "with-eval-after-load" | "after!" => self.forms(args.get(1..).unwrap_or(&[])),
            "eval-after-load" => match args.get(1) {
                Some(f) => self.form(f.unquoted(), false),
                None => Ok(()),
            },
            "use-package" => self.use_package(args, line),
            "load" | "load-file" => self.load_form(args, line),
            "find-file" if top => {
                self.not_here(line, "find-file (initial-buffer-choice, emacs-startup-hook)");
                Ok(())
            }
            "map!" | "general-define-key" | "general-def" => {
                self.not_here(line, "map!");
                Ok(())
            }
            h if FACE_CALLS.contains(&h) => {
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the init file sets a font, a face or a theme;
                // Grimacs's text size and font are set in Grimoire's Settings instead.
                let t = tr("Grimacs's font and size are in Settings").to_string();
                self.note(line, t);
                Ok(())
            }
            "evil-set-leader" => self.set_leader(args, line),
            "require" => {
                // (a package Grimacs has is there already; a file of the init folder loads with `load`)
                let f = args.first().map(Sexp::unquoted).and_then(Sexp::sym).unwrap_or("");
                if f != "grimacs" && !PACKAGES.contains(&f) && !QUIET_FEATURES.contains(&f) {
                    let t = format!("(require '{f}); (load \"{f}\") loads a file of the init folder");
                    self.not_here(line, &t);
                }
                Ok(())
            }
            "evil-collection-init" | "evil-collection-magit-section-setup" | "evil-collection-org-roam-setup" => self.evil_collection_init(head, args.first(), line),
            h if QUIET_CALLS.contains(&h) => Ok(()),
            h => {
                self.not_here(line, h);
                Ok(())
            }
        }
    }

    /// `(evil-collection-init)`, `(evil-collection-init 'MODE)`, `(evil-collection-init '(MODE...))` (a mode
    /// written `(MODE FEATURE...)` too) and the two setup functions: evil-collection's magit-section and org-roam
    /// keys on for the modes named (no argument: evil-collection-mode-list's). Other modes' keys Grimacs has not, and
    /// says nothing of, as evil-collection-init says nothing of a mode whose package is never loaded.
    fn evil_collection_init(&mut self, head: &str, arg: Option<&Sexp>, line: u32) -> R {
        let ec = &mut self.vars.evil_collection;
        match head {
            "evil-collection-magit-section-setup" => ec.magit_section = true,
            "evil-collection-org-roam-setup" => ec.org_roam = true,
            _ => {
                let (ms, roam) = match arg.filter(|x| !x.is_nil()) {
                    None => ec.list,
                    Some(x) if x.sym() == Some("evil-collection-mode-list") => ec.list,
                    Some(x) => Self::collection_modes(x).ok_or_else(|| self.wants_list(line, head))?,
                };
                let ec = &mut self.vars.evil_collection;
                ec.magit_section |= ms;
                ec.org_roam |= roam;
            }
        }
        Ok(())
    }

    /// Whether a list of evil-collection's modes (`'MODE`, `'(MODE...)`, `(list 'MODE...)`; a mode `(MODE
    /// FEATURE...)`) holds magit-section, and org-roam. None for any other form.
    fn collection_modes(x: &Sexp) -> Option<(bool, bool)> {
        let names: Vec<String> = match x.unquoted() {
            Sexp::Sym(_, s) if x.is_quoted() => vec![s.clone()],
            Sexp::Sym(..) => return None,
            l => {
                let items = l.items()?;
                let listed = !x.is_quoted() && items.first().and_then(Sexp::sym) == Some("list");
                let items = if listed { &items[1..] } else { &items[..] };
                let mut v = Vec::new();
                for it in items {
                    let it = if listed { it.unquoted() } else { it };
                    match it {
                        Sexp::Sym(_, s) => v.push(s.clone()),
                        l => v.push(l.items()?.first().and_then(Sexp::sym)?.to_string()),
                    }
                }
                v
            }
        };
        Some((names.iter().any(|n| n == "magit-section"), names.iter().any(|n| n == "org-roam")))
    }

    // ---- errors in words ----

    fn wants_symbol(&self, line: u32, what: &str) -> Warn {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a Lisp name (a variable or a form) that needs a
        // symbol (a name such as 'super) where the init file has something else. Keep %s as it is.
        warn(line, cformat!(tr("%s wants a symbol."), what))
    }

    fn wants_list(&self, line: u32, what: &str) -> Warn {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a Lisp name that needs a list, '(...). Keep %s as
        // it is.
        warn(line, cformat!(tr("%s wants a list."), what))
    }

    fn bad_cond(&self, line: u32, x: &Sexp) -> Warn {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a condition (when, if, cond) the init file uses
        // that Grimacs cannot work out as it loads, such as one on the buffer's state. Keep %s as it is.
        warn(line, cformat!(tr("Not a condition Grimacs knows: %s"), &x.print(60)))
    }

    fn takes_one_of(&self, line: u32, name: &str, values: &str) -> Warn {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the first %s is a variable's name, the second the values
        // it takes, as Lisp writes them ('super, 'control, 'meta). Keep each %s as it is.
        warn(line, cformat!(tr("%s takes one of: %s"), name, values))
    }

    fn cant_bind(&self, line: u32, keys: &str) -> Warn {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a key sequence (C-g) or a variable the init file
        // may not change. Keep %s as it is.
        warn(line, cformat!(tr("%s can't be bound"), keys))
    }

    // ---- settings ----

    /// `(setq NAME VALUE)`: a variable of 4.6.A set (its type and range checked), a user variable set, or a note.
    fn set(&mut self, name: &str, v: &Sexp, line: u32) -> R {
        let computer = self.env.computer;
        let num = |ld: &Self, lo: f64, hi: f64| -> R<f64> {
            let val = ld.eval(v)?;
            let n = val.num().ok_or_else(|| {
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a variable's name that takes a number.
                // Keep %s as it is.
                warn(line, cformat!(tr("%s wants a number."), name))
            })?;
            if !(lo..=hi).contains(&n) {
                let (a, b) = (crate::grimacsread::float_text(lo).trim_end_matches(".0").to_string(), crate::grimacsread::float_text(hi).trim_end_matches(".0").to_string());
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the first %s is a variable's name, the others
                // the lowest and the highest value it takes (numbers). Keep each %s as it is.
                return Err(warn(line, cformat!(tr("%s is out of range (%s to %s)."), name, &a, &b)));
            }
            Ok(n)
        };
        let boolean = |ld: &Self| -> R<bool> {
            match ld.eval(v)? {
                Val::Nil => Ok(false),
                Val::T => Ok(true),
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a variable's name that takes t or nil
                // (Lisp's true and false; keep them as they are). Keep %s as it is.
                _ => Err(warn(line, cformat!(tr("%s wants t or nil."), name))),
            }
        };
        let string = |ld: &Self| -> R<String> {
            match ld.eval(v)? {
                Val::Str(s) => Ok(s),
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a variable's name that takes a string
                // ("..."). Keep %s as it is.
                _ => Err(warn(line, cformat!(tr("%s wants a string."), name))),
            }
        };
        match name {
            "evil-mode" | "which-key-mode" | "org-pretty" | "auto-save-visited-mode" | "global-corfu-mode" | "corfu-mode" => {
                let on = boolean(self)?;
                self.set_mode(name, Some(on))
            }
            "corfu-auto" => {
                self.vars.corfu_auto = boolean(self)?;
                Ok(())
            }
            "corfu-auto-prefix" => {
                self.vars.corfu_auto_prefix = num(self, 0.0, 100.0)?.round() as usize;
                Ok(())
            }
            "corfu-auto-delay" => {
                self.vars.corfu_auto_delay_ms = (num(self, 0.0, 10.0)? * 1000.0).round() as u32;
                Ok(())
            }
            "org-roam-completion-everywhere" => {
                self.vars.completion_everywhere = boolean(self)?;
                Ok(())
            }
            "which-key-idle-delay" => {
                self.vars.wk_delay_ms = (num(self, 0.0, 10.0)? * 1000.0).round() as u32;
                Ok(())
            }
            "auto-save-visited-interval" => {
                let n = num(self, 1.0, 3600.0)?;
                self.vars.auto_save_visited_ms = (n * 1000.0).round() as u32;
                Ok(())
            }
            "auto-save-default" => {
                self.vars.auto_save_default = boolean(self)?;
                Ok(())
            }
            "auto-save-timeout" => {
                let n = num(self, 5.0, 3600.0)?;
                self.vars.auto_save_timeout_ms = (n * 1000.0).round() as u32;
                Ok(())
            }
            "make-backup-files" => {
                self.vars.backups = boolean(self)?;
                Ok(())
            }
            "backup-directory-alist" => {
                let val = self.eval(v)?;
                let dir = match &val {
                    Val::Nil => None,
                    Val::Data(x) => {
                        let items = x.items().filter(|i| i.len() == 1).ok_or_else(|| self.wants_list(line, name))?;
                        match &items[0] {
                            Sexp::Dotted(_, a, b) if a.len() == 1 && a[0].str() == Some(".") && b.str().is_some() => b.str().map(str::to_string),
                            _ => return Err(self.wants_list(line, name)),
                        }
                    }
                    _ => return Err(self.wants_list(line, name)),
                };
                self.vars.backup_dir = dir;
                Ok(())
            }
            "default-directory" => {
                let s = string(self)?;
                self.vars.default_directory = Some(s);
                Ok(())
            }
            "initial-buffer-choice" => {
                self.vars.initial = match self.eval(v)? {
                    Val::Nil => Initial::Dashboard,
                    Val::T => Initial::Scratch,
                    Val::Str(s) => Initial::Path(s),
                    _ => return Err(warn(line, cformat!(tr("%s wants a string."), name))),
                };
                Ok(())
            }
            "inhibit-startup-screen" | "inhibit-startup-message" | "inhibit-splash-screen" => {
                self.vars.inhibit_startup = boolean(self)?;
                Ok(())
            }
            "recentf-max-saved-items" => {
                let n = num(self, 0.0, 100.0)?;
                if n.fract() != 0.0 {
                    return Err(warn(line, cformat!(tr("%s wants a number."), name)));
                }
                self.vars.recentf_max = n as usize;
                Ok(())
            }
            "fill-column" => {
                let n = num(self, 1.0, 1000.0)?;
                if n.fract() != 0.0 {
                    return Err(warn(line, cformat!(tr("%s wants a number."), name)));
                }
                self.vars.fill_column = n as usize;
                Ok(())
            }
            "use-short-answers" => {
                self.vars.short_answers = boolean(self)?;
                Ok(())
            }
            "evil-want-C-u-scroll" => {
                self.vars.evil_c_u_scroll = boolean(self)?;
                Ok(())
            }
            "evil-want-Y-yank-to-eol" => {
                self.vars.evil_y_eol = boolean(self)?;
                Ok(())
            }
            "evil-want-C-i-jump" => {
                self.vars.evil_c_i_jump = boolean(self)?;
                Ok(())
            }
            "evil-want-C-u-delete" => {
                self.vars.evil_c_u_delete = boolean(self)?;
                Ok(())
            }
            "evil-want-C-d-scroll" => {
                self.vars.evil_c_d_scroll = boolean(self)?;
                Ok(())
            }
            "evil-want-C-w-delete" => {
                self.vars.evil_c_w_delete = boolean(self)?;
                Ok(())
            }
            "evil-shift-width" => {
                let n = num(self, 1.0, 16.0)?;
                if n.fract() != 0.0 {
                    return Err(warn(line, cformat!(tr("%s wants a number."), name)));
                }
                self.vars.evil_shift_width = n as usize;
                Ok(())
            }
            "org-startup-indented" => {
                self.vars.startup_indented = boolean(self)?;
                Ok(())
            }
            "org-blank-before-new-entry" => {
                // (an alist of `(heading . X)` and `(plain-list-item . X)`, X t, nil or auto; a key left out is nil, as
                // Org reads it; any other key is Org's own business and left alone)
                let val = self.eval(v)?;
                let items: Vec<Sexp> = match &val {
                    Val::Nil => Vec::new(),
                    Val::Data(x) => match x.items() {
                        Some(i) => i.to_vec(),
                        None => return Err(self.wants_list(line, name)),
                    },
                    _ => return Err(self.wants_list(line, name)),
                };
                let mut nb = NewEntryBlank { heading: BlankBefore::Never, item: BlankBefore::Never };
                for it in &items {
                    let Sexp::Dotted(_, k, x) = it else { return Err(self.wants_list(line, name)) };
                    let (Some(key), Some(x)) = (k.first().filter(|_| k.len() == 1).and_then(Sexp::sym), x.sym()) else {
                        return Err(self.wants_list(line, name));
                    };
                    let b = match x {
                        "t" => BlankBefore::Always,
                        "nil" => BlankBefore::Never,
                        "auto" => BlankBefore::Auto,
                        _ => return Err(self.takes_one_of(line, name, "t, nil, auto")),
                    };
                    match key {
                        "heading" => nb.heading = b,
                        "plain-list-item" => nb.item = b,
                        _ => {}
                    }
                }
                self.vars.new_entry_blank = nb;
                Ok(())
            }
            "mac-command-modifier" | "ns-command-modifier" => {
                self.vars.command_mod = match self.eval(v)? {
                    Val::Sym(s) if s == "super" => CmdMod::Super,
                    Val::Sym(s) if s == "control" => CmdMod::Control,
                    Val::Sym(s) if s == "meta" => CmdMod::Meta,
                    Val::Sym(_) => return Err(self.takes_one_of(line, name, "'super, 'control, 'meta")),
                    _ => return Err(self.wants_symbol(line, name)),
                };
                Ok(())
            }
            "grimacs-file-reach" => match self.eval(v)? {
                Val::Sym(s) if s == "notes" => {
                    self.vars.notes_only = true;
                    Ok(())
                }
                // (home: what a computer has until it is narrowed; it can never widen again)
                Val::Sym(s) if s == "home" && !self.vars.notes_only => Ok(()),
                Val::Sym(_) => Err(self.takes_one_of(line, name, "'notes")),
                _ => Err(self.wants_symbol(line, name)),
            },
            "org-roam-dailies-directory" => {
                let s = string(self)?;
                let d = s.trim_end_matches('/');
                if !crate::roam::roam_rel_ok(d, false) {
                    return Err(warn(line, cformat!(tr("%s is out of range (%s to %s)."), name, "\"daily/\"", "\"a/b/c/\"")));
                }
                self.vars.dailies_dir = d.to_string();
                Ok(())
            }
            "org-roam-capture-templates" | "org-roam-dailies-capture-templates" => {
                let x = self.data_of(v, line, name)?;
                let (tpls, notes) = crate::grimacscapture::templates_of(name, &x);
                for n in notes {
                    self.not_here(line, &n);
                }
                let tpls = (!tpls.is_empty()).then_some(tpls);
                if name == "org-roam-capture-templates" {
                    self.vars.capture_templates = tpls;
                } else {
                    self.vars.dailies_templates = tpls;
                }
                Ok(())
            }
            "org-roam-extract-new-file-path" => {
                self.vars.extract_path = string(self)?;
                Ok(())
            }
            "evil-collection-want-unimpaired-p" => {
                self.vars.evil_collection.unimpaired = boolean(self)?;
                Ok(())
            }
            "evil-collection-magit-section-use-z-for-folds" => {
                self.vars.evil_collection.z_folds = boolean(self)?;
                Ok(())
            }
            "evil-collection-mode-list" => {
                // (a list written out; or the list with a mode taken out, as `(remove 'MODE evil-collection-mode-list)`
                // or delete or delq writes it)
                let items = v.items().unwrap_or_default();
                let head = items.first().and_then(Sexp::sym).unwrap_or("");
                let ec = &mut self.vars.evil_collection;
                if matches!(head, "remove" | "delete" | "delq") && items.len() == 3 && items[2].sym() == Some("evil-collection-mode-list") {
                    let gone = items[1].unquoted().sym().unwrap_or("");
                    ec.list = (ec.list.0 && gone != "magit-section", ec.list.1 && gone != "org-roam");
                    return Ok(());
                }
                let list = Self::collection_modes(v).ok_or_else(|| self.wants_list(line, name))?;
                self.vars.evil_collection.list = list;
                Ok(())
            }
            "org-roam-mode-sections" => {
                // (a list of section functions, as `(list #'a #'b)` or `'(a b)` writes it; one with its keywords as a
                // list of its own, `(list #'org-roam-backlinks-section :unique t)`)
                let items: Vec<Sexp> = match v.unquoted() {
                    Sexp::Sym(_, s) if s == "nil" => Vec::new(),
                    x => match x.items() {
                        Some(i) if matches!(v, Sexp::Quote(..)) => i.to_vec(),
                        Some(i) if i.first().and_then(Sexp::sym) == Some("list") => i[1..].to_vec(),
                        _ => return Err(self.wants_list(line, name)),
                    },
                };
                let mut out = Vec::new();
                for it in &items {
                    match RoamSection::of_sexp(it) {
                        Ok(Some(s)) => out.push(s),
                        Ok(None) => return Err(self.wants_list(line, name)),
                        Err(f) => self.not_here(line, &f),
                    }
                }
                self.vars.roam_sections = out;
                Ok(())
            }
            "user-full-name" => {
                self.vars.full_name = string(self)?;
                Ok(())
            }
            "org-roam-link-auto-replace" => {
                self.vars.link_auto_replace = boolean(self)?;
                Ok(())
            }
            "org-roam-node-display-template" => {
                if let Some(t) = self.display_template(v, line)? {
                    self.vars.node_template = t;
                }
                Ok(())
            }
            "user-mail-address" => {
                self.vars.mail = string(self)?;
                Ok(())
            }
            "create-lockfiles" => boolean(self).map(|_| ()),
            "auto-mode-alist" => {
                let val = self.eval(v)?;
                let Val::Data(x) = val else { return Err(self.wants_list(line, name)) };
                let items = x.items().ok_or_else(|| self.wants_list(line, name))?.to_vec();
                for e in &items {
                    self.mode_add(e, line)?;
                }
                Ok(())
            }
            "org-roam-directory" if self.env.computer => {
                // On a computer it chooses the notes folder (#565), settled once a run: roam.rs's roam_dir_chosen.
                let typed = string(self)?;
                if let Some(r) = crate::light::files_reach() {
                    match crate::roam::roam_dir_of(&typed, r) {
                        Err(()) => {
                            // TRANSLATORS: an error line of Grimacs's *Warnings* buffer: org-roam-directory names
                            // a folder Grimacs cannot use; the first %s is what the init file wrote, the second
                            // the notes folder in use (a folder's path). Keep both %s as they are.
                            return Err(warn(line, cformat!(tr("org-roam-directory: %s is not a folder inside your home folder; the notes stay in %s"), &typed, &self.env.notes_shown)));
                        }
                        Ok(d) if d != crate::roam::roam_dir() => {
                            let shown = format!("{}/", crate::gfile::abbreviate(&d, r));
                            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: org-roam-directory names another
                            // folder than this run's; the first %s is that folder, the second the one in use.
                            // Keep both %s as they are.
                            let t = cformat!(tr("org-roam-directory: the notes move to %s at Grimoire's next start (until then %s)"), &shown, &self.env.notes_shown);
                            self.note(line, t);
                        }
                        Ok(_) => {}
                    }
                }
                self.vars.roam_dir = Some(typed);
                Ok(())
            }
            "org-roam-directory" => {
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the init file sets org-roam-directory; Grimacs
                // keeps its notes in one place, %s (a folder's path). Keep %s as it is.
                let t = cformat!(tr("Grimacs keeps its notes in %s"), &self.env.notes_shown);
                self.note(line, t);
                Ok(())
            }
            "user-emacs-directory" | "user-init-file" | "system-type" => Err(self.cant_bind(line, name)),
            n if QUIET_VARS.contains(&n) => Ok(()),
            n if n.starts_with("dashboard-") => {
                // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the init file sets the dashboard's variables,
                // which Grimacs does not have (its start screen is fixed).
                let t = tr("Not in Grimacs: dashboard settings").to_string();
                self.note(line, t);
                Ok(())
            }
            n if self.d.uvars.iter().any(|(u, _)| u == n) => {
                let val = self.eval(v)?;
                let val = self.uvar_value(n, val, line)?;
                self.uvar_push(n, val, line)
            }
            n => {
                let _ = computer;
                // (Emacs's setq makes the variable: a string, number, t or nil is kept, so the forms after it can
                // read it; Grimacs has nothing that uses it, which the note says)
                if let Ok(val) = self.eval(v) {
                    if !matches!(val, Val::Data(_)) {
                        self.uvar_push(n, val, line)?;
                    }
                }
                self.not_here(line, n);
                Ok(())
            }
        }
    }

    /// org-roam-node-display-template's value (#610): a string, `(concat ...)` of them and `(propertize S 'face F)`
    /// (S drawn gray). A function is not carried (a note; None: the rows stay `${title}`), and a field Grimacs has no
    /// value for is a note too (it shows empty).
    fn display_template(&mut self, v: &Sexp, line: u32) -> R<Option<crate::roamdisplay::NodeTemplate>> {
        let mut parts = Vec::new();
        if !self.template_parts(v, false, &mut parts, line, 0)? {
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the init file sets org-roam-node-display-template
            // (%s) to a function, which Grimacs does not run; node-find's rows show the node's title. Keep %s and
            // ${title} as they are.
            let t = cformat!(tr("%s: a function is not carried; the rows show ${title}"), "org-roam-node-display-template");
            self.note(line, t);
            return Ok(None);
        }
        let t = crate::roamdisplay::node_template(&parts);
        for f in &t.others {
            self.not_here(line, f);
        }
        Ok(Some(t))
    }

    /// A template's strings in order, each gray or not; false for a function.
    fn template_parts(&mut self, x: &Sexp, gray: bool, out: &mut Vec<(String, bool)>, line: u32, depth: u32) -> R<bool> {
        if depth > 16 {
            return Err(warn(line, cformat!(tr("%s wants a string."), "org-roam-node-display-template")));
        }
        match x {
            Sexp::Str(_, s) => out.push((s.clone(), gray)),
            Sexp::Function(..) => return Ok(false),
            Sexp::Quote(_, y) if matches!(**y, Sexp::Sym(..) | Sexp::List(..)) => return Ok(false),
            Sexp::List(_, items) => match items.first().and_then(Sexp::sym) {
                Some("lambda") | Some("function") => return Ok(false),
                Some("concat") => {
                    for a in &items[1..] {
                        if !self.template_parts(a, gray, out, line, depth + 1)? {
                            return Ok(false);
                        }
                    }
                }
                Some("propertize") => {
                    // (a face, or font-lock-face, among its properties: gray)
                    let face = items[2.min(items.len())..].iter().step_by(2).any(|k| matches!(k.unquoted().sym(), Some("face") | Some("font-lock-face")));
                    let Some(s) = items.get(1) else { return Err(warn(line, cformat!(tr("%s wants a string."), "propertize"))) };
                    return self.template_parts(s, gray || face, out, line, depth + 1);
                }
                _ => match self.eval(x)? {
                    Val::Str(s) => out.push((s, gray)),
                    _ => return Err(warn(line, cformat!(tr("%s wants a string."), "org-roam-node-display-template"))),
                },
            },
            _ => match self.eval(x)? {
                Val::Str(s) => out.push((s, gray)),
                _ => return Err(warn(line, cformat!(tr("%s wants a string."), "org-roam-node-display-template"))),
            },
        }
        Ok(true)
    }

    /// A list's value as data: `'(...)`, or `` `(...) `` with its `,x` worked out (a string, a number, a symbol);
    /// nil an empty list.
    fn data_of(&self, v: &Sexp, line: u32, name: &str) -> R<Sexp> {
        if let Sexp::Backquote(_, y) = v {
            if quoted_has_unquote(y) {
                return self.unquote_in(y);
            }
        }
        match self.eval(v)? {
            Val::Nil => Ok(Sexp::List(line, Vec::new())),
            Val::Data(x) => Ok(x),
            _ => Err(self.wants_list(line, name)),
        }
    }

    /// A backquoted form with each `,x` replaced by its value.
    fn unquote_in(&self, x: &Sexp) -> R<Sexp> {
        Ok(match x {
            Sexp::Unquote(l, y) => match self.eval(y)? {
                Val::Str(s) => Sexp::Str(*l, s),
                Val::Int(n) => Sexp::Int(*l, n),
                Val::Float(f) => Sexp::Float(*l, f),
                Val::Sym(s) => Sexp::Sym(*l, s),
                Val::T => Sexp::Sym(*l, "t".into()),
                Val::Nil => Sexp::Sym(*l, "nil".into()),
                Val::Data(d) => d,
            },
            Sexp::List(l, v) => Sexp::List(*l, v.iter().map(|y| self.unquote_in(y)).collect::<R<Vec<_>>>()?),
            Sexp::Vector(l, v) => Sexp::Vector(*l, v.iter().map(|y| self.unquote_in(y)).collect::<R<Vec<_>>>()?),
            Sexp::Dotted(l, v, t) => Sexp::Dotted(*l, v.iter().map(|y| self.unquote_in(y)).collect::<R<Vec<_>>>()?, Box::new(self.unquote_in(t)?)),
            y => y.clone(),
        })
    }

    /// A user variable's value: a string, a number, t or nil (quoted symbols too).
    fn uvar_value(&self, name: &str, val: Val, line: u32) -> R<Val> {
        match val {
            Val::Data(_) => Err(warn(line, cformat!(tr("%s wants a string."), name))),
            v => Ok(v),
        }
    }

    fn defvar(&mut self, head: &str, args: &[Sexp], line: u32) -> R {
        let name = args.first().and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, head))?.to_string();
        if var_known(&name) {
            // (Grimacs's own variables are always bound: defvar leaves them, as Emacs's does)
            if head == "defconst" {
                if let Some(v) = args.get(1) {
                    return self.set(&name, v, line);
                }
            }
            return Ok(());
        }
        let val = match args.get(1) {
            Some(v) => self.eval(v)?,
            None => Val::Nil,
        };
        let val = self.uvar_value(&name, val, line)?;
        // (defvar leaves a variable already set; defconst and defcustom's Customize do not run twice either)
        if head == "defvar" && self.d.uvars.iter().any(|(u, _)| *u == name) {
            return Ok(());
        }
        self.uvar_push(&name, val, line)
    }

    /// A user variable's value kept (the last one read wins), within VARS_MAX settings and VAR_BYTES_MAX bytes.
    fn uvar_push(&mut self, name: &str, val: Val, line: u32) -> R {
        let size = name.len() + if let Val::Str(s) = &val { s.len() } else { 8 };
        if self.d.uvars.len() >= VARS_MAX || self.ubytes + size > VAR_BYTES_MAX {
            return Err(self.limit(line, "256 KiB of variables"));
        }
        self.ubytes += size;
        self.d.uvars.push((name.to_string(), val));
        Ok(())
    }

    /// `(add-to-list 'LIST ELEMENT)`.
    fn add_to_list(&mut self, args: &[Sexp], line: u32) -> R {
        let list = args.first().map(Sexp::unquoted).and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, "add-to-list"))?.to_string();
        match list.as_str() {
            "auto-mode-alist" => {
                let e = args.get(1).map(Sexp::unquoted).ok_or_else(|| self.wants_list(line, "auto-mode-alist"))?.clone();
                self.mode_add(&e, line)
            }
            "org-roam-mode-sections" => {
                // (add-to-list's APPEND: at the end; else at the front; nothing when it is there)
                let e = args.get(1).ok_or_else(|| self.wants_list(line, "org-roam-mode-sections"))?;
                let s = match RoamSection::of_sexp(e) {
                    Ok(Some(s)) => s,
                    Ok(None) => return Err(self.wants_list(line, "org-roam-mode-sections")),
                    Err(f) => {
                        self.not_here(line, &f);
                        return Ok(());
                    }
                };
                let append = match args.get(2) {
                    Some(x) => !matches!(self.eval(x)?, Val::Nil),
                    None => false,
                };
                let v = &mut self.vars.roam_sections;
                if !v.contains(&s) {
                    if append {
                        v.push(s);
                    } else {
                        v.insert(0, s);
                    }
                }
                Ok(())
            }
            "load-path" | "package-archives" | "custom-theme-load-path" => Ok(()),
            "org-roam-capture-templates" | "org-roam-dailies-capture-templates" => {
                // (one template added to the list there is, org-roam's default at first: in front, or at the end with
                // APPEND; one already there not added again)
                let x = args.get(1).ok_or_else(|| self.wants_list(line, &list))?;
                let x = self.data_of(x, line, &list)?;
                let (tpls, notes) = crate::grimacscapture::templates_of(&list, &Sexp::List(line, vec![x]));
                for n in notes {
                    self.not_here(line, &n);
                }
                let append = match args.get(2) {
                    Some(a) => !matches!(self.eval(a)?, Val::Nil),
                    None => false,
                };
                let cap = list == "org-roam-capture-templates";
                let have = if cap { &mut self.vars.capture_templates } else { &mut self.vars.dailies_templates };
                let mut all = have.take().unwrap_or_else(if cap { crate::grimacscapture::default_capture } else { crate::grimacscapture::default_dailies });
                for t in tpls {
                    if all.contains(&t) {
                        continue;
                    }
                    if append {
                        all.push(t);
                    } else {
                        all.insert(0, t);
                    }
                }
                *have = Some(all);
                Ok(())
            }
            l => {
                self.not_here(line, l);
                Ok(())
            }
        }
    }

    /// One auto-mode-alist entry added: `("\\.EXT\\'" . MODE)`, MODE one of five (another mode is a note, the
    /// entry skipped).
    fn mode_add(&mut self, e: &Sexp, line: u32) -> R {
        let bad = || warn(line, cformat!(tr("%s wants a list."), "auto-mode-alist"));
        let Sexp::Dotted(_, a, m) = e else { return Err(bad()) };
        let (Some(re), Some(mode)) = (a.first().and_then(Sexp::str).filter(|_| a.len() == 1), m.unquoted().sym()) else { return Err(bad()) };
        let ext = re.strip_prefix("\\.").and_then(|r| r.strip_suffix("\\'")).filter(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
        let Some(ext) = ext else {
            return Err(self.takes_one_of(line, "auto-mode-alist", "\"\\\\.EXT\\\\'\""));
        };
        let mode = match mode {
            "org-mode" => "Org",
            "markdown-mode" | "gfm-mode" => "Markdown",
            "text-mode" => "Text",
            "emacs-lisp-mode" | "lisp-interaction-mode" => "Emacs-Lisp",
            "fundamental-mode" => "Fundamental",
            other => {
                self.not_here(line, other);
                return Ok(());
            }
        };
        self.d.modes.push((format!(".{}", ext.to_ascii_lowercase()), mode));
        Ok(())
    }

    /// A mode's argument as Emacs takes it from Lisp: none, nil, t or a positive number turn it on; zero or a
    /// negative number off; `'toggle` toggles (None).
    fn mode_arg(&self, a: Option<&Sexp>, line: u32) -> R<Option<bool>> {
        let Some(a) = a else { return Ok(Some(true)) };
        if a.unquoted().sym() == Some("toggle") {
            return Ok(None);
        }
        Ok(Some(match self.eval(a)? {
            Val::Nil | Val::T => true,
            Val::Int(n) => n > 0,
            Val::Float(f) => f > 0.0,
            _ => return Err(warn(line, cformat!(tr("%s wants a number."), "mode"))),
        }))
    }

    fn set_mode(&mut self, name: &str, on: Option<bool>) -> R {
        let v = &mut self.vars;
        match name {
            "evil-mode" => v.evil = Some(on.unwrap_or(!v.evil.unwrap_or(false))),
            "which-key-mode" => v.which_key = on.unwrap_or(!v.which_key),
            "org-pretty" => v.pretty = Some(on.unwrap_or(!v.pretty.unwrap_or(true))),
            "auto-save-visited-mode" => v.auto_save_visited = on.unwrap_or(!v.auto_save_visited),
            "global-corfu-mode" | "corfu-mode" => v.corfu = on.unwrap_or(!v.corfu),
            _ => {}
        }
        Ok(())
    }

    // ---- values ----

    /// A value as the forms may write one (design 4.6.C): strings, numbers, t, nil, quoted data, concat,
    /// format-time-string, expand-file-name, file-name-concat, file-truename, and the variables.
    fn eval(&self, x: &Sexp) -> R<Val> {
        eval_in(&self.vars, &self.d.uvars, self.env, x, 0)
    }

    /// A condition worked out now (design 4.6.E).
    fn cond(&self, x: &Sexp) -> R<bool> {
        cond_in(self, x, 0)
    }

    // ---- keys ----

    /// The map a form names: Some(map), or None when it is a map Grimacs lacks (a note).
    fn map_of(&mut self, x: Option<&Sexp>, line: u32) -> R<Option<MapKey>> {
        let name = x.map(Sexp::unquoted).and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, "keymap"))?.to_string();
        if let Some((_, m)) = MAPS.iter().find(|(n, _)| *n == name) {
            return Ok(Some(*m));
        }
        self.not_here(line, &name);
        Ok(None)
    }

    /// evil-define-key's states: a symbol, a list of them, or nil (every state).
    fn states_of(&mut self, x: Option<&Sexp>, line: u32) -> R<Vec<State>> {
        let x = x.map(Sexp::unquoted).ok_or_else(|| self.wants_symbol(line, "evil-define-key"))?;
        let one = |s: &str| match s {
            "normal" => Some(State::Normal),
            "insert" => Some(State::Insert),
            "visual" => Some(State::Visual),
            "motion" => Some(State::Motion),
            _ => None,
        };
        if x.is_nil() {
            return Ok(vec![State::Normal, State::Insert, State::Visual]);
        }
        let names: Vec<&str> = match x {
            Sexp::Sym(_, s) => vec![s.as_str()],
            Sexp::List(_, v) => v.iter().filter_map(Sexp::sym).collect(),
            _ => return Err(self.wants_symbol(line, "evil-define-key")),
        };
        let mut out = Vec::new();
        for n in names {
            match one(n) {
                Some(s) => out.push(s),
                None => self.not_here(line, n),
            }
        }
        Ok(out)
    }

    /// `(evil-define-key STATE MAP KEY DEF [KEY DEF]...)`.
    fn evil_define_key(&mut self, args: &[Sexp], line: u32) -> R {
        let states = self.states_of(args.first(), line)?;
        let map = args.get(1).map(Sexp::unquoted).ok_or_else(|| self.wants_symbol(line, "evil-define-key"))?;
        let mode = match map.sym() {
            Some("global") => Mode::Global,
            Some(n) => match MAPS.iter().find(|(m, _)| *m == n) {
                Some((_, (State::Emacs, mode))) => *mode,
                Some((_, (_, mode))) => *mode,
                None => {
                    self.not_here(line, n);
                    return Ok(());
                }
            },
            None => return Err(self.wants_symbol(line, "evil-define-key")),
        };
        let mut k = 2;
        while k < args.len() {
            for &s in &states {
                self.bind_form((s, mode), args.get(k), args.get(k + 1), KeyStyle::Raw, line)?;
            }
            k += 2;
        }
        Ok(())
    }

    /// `(evil-set-leader STATE KEY [LOCALLEADER])`: KEY (one key) is `<leader>` in STATE (a state, a list of them,
    /// or nil for all), as in Evil; a key set before for a state stays its leader too. No local leader: a note.
    fn set_leader(&mut self, args: &[Sexp], line: u32) -> R {
        if args.get(2).is_some_and(|x| !x.is_nil()) {
            self.not_here(line, "<localleader>");
            return Ok(());
        }
        let x = args.first().map(Sexp::unquoted).ok_or_else(|| self.wants_symbol(line, "evil-set-leader"))?;
        let names: Vec<&str> = match x {
            _ if x.is_nil() => vec!["nil"],
            Sexp::Sym(_, s) => vec![s.as_str()],
            Sexp::List(_, v) => v.iter().filter_map(Sexp::sym).collect(),
            _ => return Err(self.wants_symbol(line, "evil-set-leader")),
        };
        let mut bits = 0u8;
        for n in names {
            bits |= match n {
                "nil" => LEAD_ALL,
                "normal" => LEAD_NORMAL,
                "visual" => LEAD_VISUAL,
                "insert" => LEAD_INSERT,
                "replace" => LEAD_REPLACE,
                "emacs" => LEAD_EMACS,
                "motion" => LEAD_NORMAL | LEAD_VISUAL,
                // (operator-pending: Grimacs's leader never comes after an operator)
                "operator" => 0,
                _ => {
                    self.not_here(line, n);
                    0
                }
            };
        }
        let key = args.get(1).ok_or_else(|| warn(line, cformat!(tr("Not a key: %s"), "nil")))?;
        let keys = match self.keys_of(key, KeyStyle::Kbd, false, line)? {
            Ok(k) => k,
            Err(_) => return Err(warn(line, cformat!(tr("Not a key: %s"), &key.print(40)))),
        };
        if keys.len() != 1 {
            // (a leader of several keys: the form and its keys named)
            self.not_here(line, &format!("evil-set-leader {}", keys.join(" ")));
            return Ok(());
        }
        let k = keys.into_iter().next().unwrap_or_default();
        if RESERVED.contains(&k.as_str()) {
            return Err(self.cant_bind(line, &k));
        }
        if bits == 0 {
            return Ok(());
        }
        // (a key set before stays the leader too, as Evil's binding of it stays)
        match self.vars.leader.iter_mut().find(|(_, x)| *x == k) {
            Some((b, _)) => *b |= bits,
            None => self.vars.leader.push((bits, k)),
        }
        Ok(())
    }

    /// A key as a form gives it: `(kbd "...")`, a string, a vector; and whether it is a `[remap CMD]` (its command).
    fn keys_of(&self, x: &Sexp, style: KeyStyle, leader: bool, line: u32) -> R<Result<Vec<String>, Cmd>> {
        let not_key = |t: &str| {
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a key as the init file writes it, which is no
            // key Grimacs can read (kbd's syntax: C-c j, <f5>, M-<left>). Keep %s as it is.
            warn(line, cformat!(tr("Not a key: %s"), t))
        };
        let remap = |ld: &Self, name: &str| -> R<Result<Vec<String>, Cmd>> {
            let n = name.trim_start_matches('<').trim_end_matches('>');
            cmd_by_name(n).map(Err).ok_or_else(|| ld.not_command(line, n))
        };
        match x {
            Sexp::List(_, v) if v.first().and_then(Sexp::sym) == Some("kbd") => {
                let s = v.get(1).and_then(Sexp::str).ok_or_else(|| not_key(&x.print(40)))?;
                if let Some(rest) = s.strip_prefix("<remap>") {
                    return remap(self, rest.trim());
                }
                kbd(s, leader).map(Ok).map_err(|w| not_key(&w))
            }
            Sexp::Str(_, s) => {
                if let Some(rest) = s.strip_prefix("<remap>") {
                    return remap(self, rest.trim());
                }
                match style {
                    KeyStyle::Kbd => kbd(s, leader).map(Ok).map_err(|w| not_key(&w)),
                    KeyStyle::Raw => {
                        // (evil-define-key's strings take kbd's syntax too where they read as it, as most configs
                        // write them with kbd anyway; `<leader>` above all)
                        if leader && s.contains('<') {
                            return kbd(s, leader).map(Ok).map_err(|w| not_key(&w));
                        }
                        string_keys(s).map(Ok).map_err(|w| not_key(&w))
                    }
                }
            }
            Sexp::Vector(_, v) => {
                if v.first().and_then(Sexp::sym) == Some("remap") {
                    let n = v.get(1).and_then(Sexp::sym).ok_or_else(|| not_key(&x.print(40)))?;
                    return remap(self, n);
                }
                vector_keys(v).map(Ok).map_err(|w| not_key(&w))
            }
            _ => Err(not_key(&x.print(40))),
        }
    }

    fn not_command(&self, line: u32, name: &str) -> Warn {
        warn(line, Ld::not_command_text(name))
    }

    /// What a binding runs, as a form writes it.
    fn def_of(&mut self, x: Option<&Sexp>, style: KeyStyle, line: u32) -> R<Def> {
        let Some(x) = x else { return Ok(Def::Nil) };
        if x.is_nil() {
            return Ok(Def::Nil);
        }
        match x {
            Sexp::Quote(_, y) | Sexp::Function(_, y) => match &**y {
                Sexp::Sym(_, s) => Ok(Def::Name(s.clone())),
                Sexp::List(..) if y.head() == Some("lambda") => self.lambda(y, line).map(Def::Lambda),
                _ => Err(self.not_command(line, &x.print(40))),
            },
            Sexp::Sym(_, s) => Ok(Def::Name(s.clone())),
            Sexp::Str(_, s) => {
                let keys = match style {
                    KeyStyle::Kbd => kbd(s, false),
                    KeyStyle::Raw => string_keys(s),
                };
                keys.map(Def::Macro).map_err(|w| warn(line, cformat!(tr("Not a key: %s"), &w)))
            }
            Sexp::Vector(_, v) => vector_keys(v).map(Def::Macro).map_err(|w| warn(line, cformat!(tr("Not a key: %s"), &w))),
            Sexp::List(_, v) => match x.head() {
                Some("kmacro") | Some("kbd") => {
                    let s = v.get(1).and_then(Sexp::str).ok_or_else(|| warn(line, cformat!(tr("Not a key: %s"), &x.print(40))))?;
                    kbd(s, false).map(Def::Macro).map_err(|w| warn(line, cformat!(tr("Not a key: %s"), &w)))
                }
                Some("lambda") => self.lambda(x, line).map(Def::Lambda),
                _ => Err(self.not_command(line, &x.print(40))),
            },
            _ => Err(self.not_command(line, &x.print(40))),
        }
    }

    /// One binding made from a form's key and definition in `map`.
    fn bind_form(&mut self, map: MapKey, key: Option<&Sexp>, def: Option<&Sexp>, style: KeyStyle, line: u32) -> R {
        let key = key.ok_or_else(|| warn(line, cformat!(tr("Not a key: %s"), "nil")))?;
        let leader = map.0 != State::Emacs;
        let keys = self.keys_of(key, style, leader, line)?;
        let def = self.def_of(def, KeyStyle::Kbd, line)?;
        match keys {
            Ok(keys) => self.bind(map, keys, def, line),
            Err(cmd) => {
                if self.d.binds.len() + self.d.remaps.len() >= BINDS_MAX {
                    return Err(self.limit(line, "1000 key bindings"));
                }
                let src = self.src(line);
                self.d.remaps.push((cmd, def, src));
                Ok(())
            }
        }
    }

    /// A binding made, after its guards: the reserved keys, prefixes, keys under a command, insert state's rule and
    /// the bound on bindings.
    fn bind(&mut self, map: MapKey, keys: Vec<String>, def: Def, line: u32) -> R {
        let seq = keys.join(" ");
        if keys.len() > KEYS_MAX {
            return Err(warn(line, cformat!(tr("Not a key: %s"), &seq)));
        }
        // (C-g and ESC anywhere in a sequence, M-x at its start: the ways back)
        if keys.iter().any(|k| RESERVED[..2].contains(&k.as_str())) || RESERVED.contains(&keys[0].as_str()) {
            return Err(self.cant_bind(line, &seq));
        }
        // (a key with keys under it: the built-in tables' prefixes, the leader's, the map's own)
        let head = format!("{seq} ");
        // (`<leader>` against Grimacs's own leader table, which writes it SPC)
        let lead_head = leader_builtin(&seq).map(|s| format!("{s} "));
        let built_in_prefix = BINDINGS.iter().any(|(k, _)| k.starts_with(&head))
            || lead_head.as_ref().is_some_and(|h| LEADER.iter().any(|(k, _)| k.starts_with(h.as_str())))
            || MODE_KEYS.iter().any(|(_, k, _)| k.starts_with(&head));
        let own_prefix = self.d.binds.iter().any(|(m, k, d, _)| *m == Some(map) && k.starts_with(&head) && !matches!(d, Def::Nil));
        if built_in_prefix || own_prefix {
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a key sequence that leads to more keys (C-x,
            // C-c n), which the init file may not bind. Keep %s as it is.
            return Err(warn(line, cformat!(tr("%s has keys under it: bind a key under it instead"), &seq)));
        }
        // (a key under one that runs a command: C-x C-f x would take C-x C-f away)
        for n in 1..keys.len() {
            let p = keys[..n].join(" ");
            let lp = leader_builtin(&p);
            let built_in = BINDINGS.iter().any(|(k, _)| *k == p) || lp.as_ref().is_some_and(|lp| LEADER.iter().any(|(k, _)| k == lp)) || MODE_KEYS.iter().any(|(_, k, _)| *k == p);
            let own = self.d.binds.iter().rev().find(|(m, k, _, _)| *m == Some(map) && *k == p).is_some_and(|(_, _, d, _)| !matches!(d, Def::Nil));
            if built_in || own {
                return Err(self.cant_bind(line, &seq));
            }
        }
        if map.0 == State::Insert && !(chord_held(&keys[0]) || keys[0].starts_with('<') || matches!(keys[0].as_str(), "RET" | "TAB" | "DEL" | "SPC")) {
            // (jk and the like, an escape typed as letters: a later lane)
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a key the init file binds in evil's insert
            // state that starts with a plain letter (which insert state types); such a binding is skipped. Keep %s as
            // it is.
            let t = cformat!(tr("%s: keys in insert state start with C-, M- or a named key"), &seq);
            self.note(line, t);
            return Ok(());
        }
        if self.d.binds.len() + self.d.remaps.len() >= BINDS_MAX {
            return Err(self.limit(line, "1000 key bindings"));
        }
        if let Some(k) = keys.iter().find(|k| !typeable(k)) {
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a key the init file binds that no keyboard
            // gives Grimacs (C-M-x: Ctrl with Alt is AltGr, which types characters; F11 and F12); the binding is
            // skipped. Keep %s and C-M- as they are.
            let t = cformat!(tr("Grimacs can't read %s (no C-M- chords, F11 or F12): skipped"), k.as_str());
            self.note(line, t);
            return Ok(());
        }
        let src = self.src(line);
        self.d.binds.push((Some(map), seq, def, src));
        Ok(())
    }

    /// which-key's names: KEY LABEL pairs.
    fn wk_labels(&mut self, map: MapKey, args: &[Sexp], line: u32) -> R {
        let mut k = 0;
        while k + 1 < args.len() {
            let keys = match self.keys_of(&args[k], KeyStyle::Kbd, map.0 != State::Emacs || args[k].str().is_some_and(|s| s.starts_with("SPC")), line)? {
                Ok(keys) => keys.join(" "),
                Err(_) => return Err(warn(line, cformat!(tr("Not a key: %s"), &args[k].print(40)))),
            };
            let label = match args[k + 1].unquoted() {
                Sexp::Str(_, s) => s.clone(),
                Sexp::Dotted(_, a, _) => a.first().and_then(Sexp::str).map(str::to_string).ok_or_else(|| warn(line, cformat!(tr("%s wants a string."), "which-key")))?,
                Sexp::List(_, a) => a.first().and_then(Sexp::str).map(str::to_string).ok_or_else(|| warn(line, cformat!(tr("%s wants a string."), "which-key")))?,
                _ => return Err(warn(line, cformat!(tr("%s wants a string."), "which-key"))),
            };
            self.d.wk.push((map, keys, label));
            k += 2;
        }
        Ok(())
    }

    // ---- commands ----

    /// A lambda as a binding or a hook's function: an anonymous command.
    fn lambda(&mut self, x: &Sexp, line: u32) -> R<UserCmd> {
        let v = x.items().unwrap_or(&[]);
        let args = v.get(1).ok_or_else(|| self.not_step(line, "lambda", x))?;
        if !args.is_nil() {
            return Err(self.not_step(line, "lambda", args));
        }
        self.body("lambda", &v[2..], line)
    }

    fn not_step(&self, line: u32, owner: &str, x: &Sexp) -> Warn {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the first %s is the name of a command the init file
        // defines, the second a form in it Grimacs cannot run as a step (a let, a loop, arithmetic); the command is
        // not defined. Keep both %s as they are.
        warn(line, cformat!(tr("In %s: not a step Grimacs runs: %s"), owner, &x.print(60)))
    }

    /// A command's docstring, interactive spec and steps.
    fn body(&mut self, name: &str, forms: &[Sexp], line: u32) -> R<UserCmd> {
        let mut doc = String::new();
        let mut rest = forms;
        if let (Some(Sexp::Str(_, s)), true) = (rest.first(), rest.len() > 1 || name != "lambda") {
            doc = s.clone();
            rest = &rest[1..];
        }
        // (declare forms, as defun allows them)
        while rest.first().and_then(Sexp::head) == Some("declare") {
            rest = &rest[1..];
        }
        let interactive = rest.first().and_then(Sexp::head) == Some("interactive");
        if interactive {
            rest = &rest[1..];
        }
        let mut steps = Vec::new();
        for x in rest {
            self.step(name, x, &mut steps, 0)?;
        }
        if steps.len() > STEPS_MAX {
            return Err(self.limit(line, "64 steps in a command"));
        }
        Ok(UserCmd { name: name.to_string(), doc, interactive, src: self.src(line), body: steps, broken: false })
    }

    /// One form of a body as steps (design 4.6.C's table).
    fn step(&mut self, owner: &str, x: &Sexp, out: &mut Vec<Step>, depth: u32) -> R {
        let line = x.line();
        if depth > 16 {
            return Err(self.not_step(line, owner, x));
        }
        let Some(items) = x.items().filter(|v| !v.is_empty()) else {
            return Err(self.not_step(line, owner, x));
        };
        let Some(head) = items[0].sym() else { return Err(self.not_step(line, owner, x)) };
        let args = &items[1..];
        let one = |ld: &Self| -> R<Sexp> {
            let a = args.first().filter(|_| args.len() == 1).ok_or_else(|| ld.not_step(line, owner, x))?;
            ld.eval(a)?;
            Ok(a.clone())
        };
        let step = match head {
            "progn" => {
                for y in args {
                    self.step(owner, y, out, depth + 1)?;
                }
                return Ok(());
            }
            "when" | "unless" | "if" => {
                let c = self.cond(args.first().ok_or_else(|| self.not_step(line, owner, x))?)?;
                let pick: &[Sexp] = match head {
                    "when" if c => &args[1..],
                    "unless" if !c => &args[1..],
                    "if" if c => args.get(1..2).unwrap_or(&[]),
                    "if" => args.get(2..).unwrap_or(&[]),
                    _ => &[],
                };
                for y in pick {
                    self.step(owner, y, out, depth + 1)?;
                }
                return Ok(());
            }
            "find-file" | "find-file-other-window" | "find-file-other-frame" => Step::FindFile(one(self)?),
            "dired" | "dread" => Step::Dired(one(self)?),
            "switch-to-buffer" => Step::SwitchTo(one(self)?),
            "bookmark-jump" => Step::Bookmark(one(self)?),
            "insert" => {
                for a in args {
                    self.eval(a)?;
                }
                Step::Insert(args.to_vec())
            }
            "message" => {
                let fmt = args.first().ok_or_else(|| self.not_step(line, owner, x))?;
                for a in args {
                    self.eval(a)?;
                }
                Step::Message(fmt.clone(), args[1..].to_vec())
            }
            "execute-kbd-macro" | "kmacro" => {
                let a = args.first().ok_or_else(|| self.not_step(line, owner, x))?;
                let keys = match a.unquoted() {
                    Sexp::Str(_, s) if head == "kmacro" => kbd(s, false),
                    Sexp::Str(_, s) => string_keys(s),
                    Sexp::List(_, v) if a.head() == Some("kbd") || a.head() == Some("kmacro") => v.get(1).and_then(Sexp::str).map_or(Err(a.print(40)), |s| kbd(s, false)),
                    Sexp::Vector(_, v) => vector_keys(v),
                    Sexp::Sym(_, s) => {
                        // (a macro of the user's by its name)
                        out.push(Step::Call(s.clone()));
                        return Ok(());
                    }
                    _ => Err(a.print(40)),
                }
                .map_err(|w| warn(line, cformat!(tr("Not a key: %s"), &w)))?;
                Step::Keys(self.add_macro(keys, line)?)
            }
            "goto-char" => match args.first().and_then(Sexp::head) {
                Some("point-min") => Step::GotoMin,
                Some("point-max") => Step::GotoMax,
                _ => return Err(self.not_step(line, owner, x)),
            },
            "setq" | "setq-default" | "setopt" => {
                let mut k = 0;
                while k < args.len() {
                    let name = args[k].sym().ok_or_else(|| self.not_step(line, owner, x))?.to_string();
                    let v = args.get(k + 1).cloned().unwrap_or(Sexp::Sym(line, "nil".into()));
                    // (checked now on a copy of the variables, run when the step runs)
                    let m = self.mark();
                    let r = self.set(&name, &v, line);
                    self.undo(m);
                    r?;
                    out.push(Step::Set(name, v));
                    k += 2;
                }
                return Ok(());
            }
            "evil-mode" | "which-key-mode" | "org-pretty" | "auto-save-visited-mode" | "org-indent-mode" | "global-corfu-mode" | "corfu-mode" => Step::Mode(head.to_string(), self.mode_arg(args.first(), line)?),
            "call-interactively" | "command-execute" => {
                let n = args.first().map(Sexp::unquoted).and_then(Sexp::sym).ok_or_else(|| self.not_step(line, owner, x))?;
                match cmd_by_name(n) {
                    Some(c) => Step::Cmd(c, 1),
                    None => Step::Call(n.to_string()),
                }
            }
            // (evil-collection-init in a hook's or a command's body: its keys on now, as the hook runs it)
            "evil-collection-init" | "evil-collection-magit-section-setup" | "evil-collection-org-roam-setup" => return self.evil_collection_init(head, args.first(), line),
            h if QUIET_CALLS.contains(&h) => return Ok(()),
            h => match cmd_by_name(h) {
                Some(c) => {
                    let n = match args.first() {
                        None => 1,
                        Some(Sexp::Int(_, n)) if args.len() == 1 && counts(c) && (1..=COUNT_MAX).contains(n) => *n as u16,
                        Some(_) => return Err(self.not_step(line, owner, x)),
                    };
                    Step::Cmd(c, n)
                }
                // (a command of the user's, even one defined later: compile finds it)
                None if args.is_empty() => Step::Call(h.to_string()),
                None => return Err(self.not_step(line, owner, x)),
            },
        };
        out.push(step);
        if out.len() > STEPS_MAX {
            return Err(self.limit(line, "64 steps in a command"));
        }
        Ok(())
    }

    fn add_macro(&mut self, keys: Vec<String>, line: u32) -> R<u16> {
        if keys.len() > MACRO_KEYS_MAX {
            return Err(self.limit(line, "256 keys in a macro"));
        }
        if self.d.macros.len() >= u16::MAX as usize {
            return Err(self.limit(line, "1000 key bindings"));
        }
        self.d.macros.push(keys);
        Ok((self.d.macros.len() - 1) as u16)
    }

    fn add_cmd(&mut self, c: UserCmd, line: u32) -> R {
        if self.d.cmds.len() >= CMDS_MAX {
            return Err(self.limit(line, "500 commands"));
        }
        self.d.cmds.push(c);
        Ok(())
    }

    fn builtin_redefined(&self, line: u32, name: &str) -> Warn {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the init file defines a command whose name is one of
        // Grimacs's own (%s); it is not changed. Keep %s as it is.
        warn(line, cformat!(tr("%s is a built-in command"), name))
    }

    /// `(defun NAME () [DOC] [(interactive)] STEPS...)`.
    fn defun(&mut self, args: &[Sexp], line: u32) -> R {
        let name = args.first().and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, "defun"))?.to_string();
        if cmd_by_name(&name).is_some() || builtin_extra(&name) {
            return Err(self.builtin_redefined(line, &name));
        }
        let params = args.get(1).ok_or_else(|| self.wants_list(line, "defun"))?;
        if !params.is_nil() {
            return Err(self.not_step(line, &name, params));
        }
        let c = self.body(&name, &args[2..], line)?;
        self.add_cmd(c, line)
    }

    /// `(defalias 'NAME DEF)` and `(fset 'NAME DEF)`: another name for a command, a keyboard macro, or a lambda.
    fn defalias(&mut self, args: &[Sexp], line: u32) -> R {
        let name = args.first().map(Sexp::unquoted).and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, "defalias"))?.to_string();
        let def = args.get(1);
        if name == "yes-or-no-p" && def.map(Sexp::unquoted).and_then(Sexp::sym) == Some("y-or-n-p") {
            // (use-short-answers by its older name)
            self.vars.short_answers = true;
            return Ok(());
        }
        if cmd_by_name(&name).is_some() || builtin_extra(&name) {
            return Err(self.builtin_redefined(line, &name));
        }
        let doc = args.get(2).and_then(Sexp::str).unwrap_or("").to_string();
        let src = self.src(line);
        let c = match self.def_of(def, KeyStyle::Raw, line)? {
            Def::Name(n) => UserCmd { name, doc, interactive: true, src, body: vec![Step::Call(n)], broken: false },
            Def::Macro(keys) => {
                let m = self.add_macro(keys, line)?;
                UserCmd { name, doc, interactive: true, src, body: vec![Step::Keys(m)], broken: false }
            }
            Def::Lambda(mut c) => {
                c.name = name;
                if !doc.is_empty() {
                    c.doc = doc;
                }
                c
            }
            Def::Nil => return Err(self.not_command(line, "nil")),
        };
        self.add_cmd(c, line)
    }

    // ---- hooks ----

    /// `(add-hook 'HOOK FN)` and `(remove-hook 'HOOK FN)`.
    fn hook_form(&mut self, add: bool, args: &[Sexp], line: u32) -> R {
        let name = args.first().map(Sexp::unquoted).and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, "add-hook"))?.to_string();
        let Some(&(_, h)) = HOOKS.iter().find(|(n, _)| *n == name) else {
            self.not_here(line, &name);
            return Ok(());
        };
        let def = self.def_of(args.get(1), KeyStyle::Kbd, line)?;
        self.hook_add(h, def, add, line)
    }

    fn hook_add(&mut self, h: HookId, def: Def, add: bool, line: u32) -> R {
        let def = match def {
            // ((add-hook 'after-init-hook #'evil-collection-init): its keys on, as the hook runs it)
            Def::Name(n) if n == "evil-collection-init" && add => return self.evil_collection_init(&n, None, line),
            Def::Name(n) if QUIET_CALLS.contains(&n.as_str()) => return Ok(()),
            // (corfu in a mode's hook: on in every note, the only buffers it completes in, #610)
            Def::Name(n) if n == "corfu-mode" || n == "global-corfu-mode" => {
                if add {
                    self.vars.corfu = true;
                }
                return Ok(());
            }
            Def::Lambda(mut c) => {
                c.interactive = true;
                let i = self.d.cmds.len();
                self.add_cmd(c, line)?;
                Def::Name(format!("\u{0}{i}"))
            }
            Def::Macro(keys) => {
                let m = self.add_macro(keys, line)?;
                let src = self.src(line);
                let i = self.d.cmds.len();
                self.add_cmd(UserCmd { name: "lambda".into(), doc: String::new(), interactive: true, src, body: vec![Step::Keys(m)], broken: false }, line)?;
                Def::Name(format!("\u{0}{i}"))
            }
            Def::Nil => return Err(self.not_command(line, "nil")),
            d => d,
        };
        if add && matches!(h, HookId::AfterInit | HookId::EmacsStartup) {
            if let Def::Name(n) = &def {
                if let Some(c) = cmd_by_name(n).filter(|c| LEAVING.contains(c)) {
                    // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a command that leaves Grimacs, which
                    // the init file may not run as Grimacs starts (so it always opens). Keep %s as it is.
                    return Err(warn(line, cformat!(tr("%s can't run at start"), cmd_name(c))));
                }
                if n == "kill-emacs" {
                    return Err(warn(line, cformat!(tr("%s can't run at start"), n.as_str())));
                }
            }
        }
        if add && self.d.hooks.iter().filter(|(k, _, a, _)| *k == h && *a).count() >= HOOK_MAX {
            return Err(self.limit(line, "64 functions in a hook"));
        }
        let src = self.src(line);
        self.d.hooks.push((h, def, add, src));
        Ok(())
    }

    // ---- structure ----

    /// `(use-package NAME KEYWORD ARGS...)`.
    fn use_package(&mut self, args: &[Sexp], line: u32) -> R {
        let name = args.first().and_then(Sexp::sym).ok_or_else(|| self.wants_symbol(line, "use-package"))?.to_string();
        if !PACKAGES.contains(&name.as_str()) {
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a package's name (magit) the init file
            // configures with use-package; Grimacs does not have it, so its whole block is skipped. Keep %s as it is.
            let t = cformat!(tr("Package %s is not in Grimacs; its block is skipped"), &name);
            self.note(line, t);
            return Ok(());
        }
        // (the keywords and their arguments, each run in the order use-package runs them)
        let mut kw: Vec<(&str, &[Sexp])> = Vec::new();
        let mut k = 1;
        while k < args.len() {
            let Some(key) = args[k].sym().filter(|s| s.starts_with(':')) else {
                return Err(self.wants_symbol(line, "use-package"));
            };
            let start = k + 1;
            let mut end = start;
            while end < args.len() && !args[end].sym().is_some_and(|s| s.starts_with(':')) {
                end += 1;
            }
            kw.push((key, &args[start..end]));
            k = end;
        }
        if kw.iter().any(|(k, _)| *k == ":disabled") {
            return Ok(());
        }
        for (key, a) in &kw {
            let go = match *key {
                ":if" | ":when" => a.first().map_or(Ok(true), |c| self.cond(c))?,
                ":unless" => !a.first().map_or(Ok(false), |c| self.cond(c))?,
                _ => true,
            };
            if !go {
                return Ok(());
            }
        }
        // (each keyword's entries apply on their own: one mistake skips that entry only, as forms() does)
        let order = [":init", ":custom", ":mode", ":bind", ":bind*", ":hook", ":config"];
        for key in order {
            for (_, a) in kw.iter().filter(|(k, _)| *k == key) {
                match key {
                    ":init" | ":config" => self.forms(a)?,
                    ":custom" => {
                        for e in *a {
                            let Some(items) = e.items() else {
                                let w = self.wants_list(line, ":custom");
                                self.error(w);
                                continue;
                            };
                            for entry in if items.first().and_then(Sexp::sym).is_some() { std::slice::from_ref(e) } else { items } {
                                self.part(|ld| {
                                    let v = entry.items().ok_or_else(|| ld.wants_list(line, ":custom"))?;
                                    let n = v.first().and_then(Sexp::sym).ok_or_else(|| ld.wants_symbol(line, ":custom"))?.to_string();
                                    let nil = Sexp::Sym(line, "nil".into());
                                    ld.set(&n, v.get(1).unwrap_or(&nil), line)
                                });
                            }
                        }
                    }
                    ":mode" => {
                        for e in *a {
                            for m in std::iter::once(e).chain(e.items().unwrap_or(&[]).iter()) {
                                if matches!(m, Sexp::Dotted(..)) {
                                    self.part(|ld| ld.mode_add(m, line));
                                }
                            }
                        }
                    }
                    ":bind" | ":bind*" => self.use_bind(a, line)?,
                    ":hook" => self.part(|ld| ld.use_hook(&name, a, line)),
                    _ => {}
                }
            }
        }
        const IGNORED: &[&str] = &[":ensure", ":defer", ":demand", ":after", ":commands", ":vc", ":straight", ":pin", ":load-path", ":diminish", ":delight", ":if", ":when", ":unless", ":disabled"];
        for (key, _) in &kw {
            if !order.contains(key) && !IGNORED.contains(key) {
                self.not_here(line, key);
            }
        }
        Ok(())
    }

    /// use-package's :bind: `("KEY" . CMD)` pairs, a list of them, and `:map MAP` before the ones of that map.
    fn use_bind(&mut self, a: &[Sexp], line: u32) -> R {
        let mut flat: Vec<&Sexp> = Vec::new();
        for x in a {
            match x {
                Sexp::List(_, v) if !v.is_empty() && !matches!(v[0], Sexp::Str(..)) => flat.extend(v.iter()),
                _ => flat.push(x),
            }
        }
        // (each pair on its own; a :map Grimacs lacks skips its pairs, up to the next :map)
        let mut map = Some((State::Emacs, Mode::Global));
        let mut k = 0;
        while k < flat.len() {
            let x = flat[k];
            if x.sym() == Some(":map") {
                map = match self.map_of(flat.get(k + 1).copied(), line) {
                    Ok(m) => m,
                    Err(w) => {
                        self.error(w);
                        None
                    }
                };
                k += 2;
                continue;
            }
            match x {
                Sexp::Dotted(_, a, b) if a.len() == 1 => {
                    if let Some(map) = map {
                        let def = Sexp::Quote(line, b.clone());
                        self.part(|ld| ld.bind_form(map, Some(&a[0]), Some(&def), KeyStyle::Kbd, line));
                    }
                }
                _ if x.sym().is_some_and(|s| s.starts_with(':')) => {}
                _ => {
                    let w = self.wants_list(line, ":bind");
                    self.error(w);
                }
            }
            k += 1;
        }
        Ok(())
    }

    /// use-package's :hook: `(MODE . FN)`, `((MODE MODE) . FN)`, or a mode alone (the package's mode then).
    fn use_hook(&mut self, pkg: &str, a: &[Sexp], line: u32) -> R {
        let mut entries: Vec<&Sexp> = Vec::new();
        for x in a {
            match x {
                Sexp::List(_, v) => entries.extend(v.iter()),
                _ => entries.push(x),
            }
        }
        for e in entries {
            let (modes, f): (Vec<String>, Def) = match e {
                Sexp::Dotted(_, m, f) => {
                    let names = m.iter().flat_map(|x| match x {
                        Sexp::List(_, v) => v.iter().filter_map(Sexp::sym).map(str::to_string).collect::<Vec<_>>(),
                        _ => x.sym().map(str::to_string).into_iter().collect(),
                    });
                    (names.collect(), self.def_of(Some(&Sexp::Quote(line, f.clone())), KeyStyle::Kbd, line)?)
                }
                Sexp::Sym(_, m) => (vec![m.clone()], Def::Name(format!("{}-mode", pkg.trim_end_matches("-mode")))),
                _ => return Err(self.wants_list(line, ":hook")),
            };
            for m in modes {
                let hook = if m.ends_with("-hook") { m } else { format!("{m}-hook") };
                match HOOKS.iter().find(|(n, _)| *n == hook) {
                    Some(&(_, h)) => self.hook_add(h, f.clone(), true, line)?,
                    None => self.not_here(line, &hook),
                }
            }
        }
        Ok(())
    }

    /// `(load NAME [NOERROR])` and `(load-file NAME)`: a file of the init folder read and applied.
    fn load_form(&mut self, args: &[Sexp], line: u32) -> R {
        let a = args.first().ok_or_else(|| warn(line, cformat!(tr("%s wants a string."), "load")))?;
        let noerror = args.get(1).is_some_and(|x| !x.is_nil());
        let path = match self.eval(a)? {
            Val::Str(s) => s,
            _ => return Err(warn(line, cformat!(tr("%s wants a string."), "load"))),
        };
        // (a plain name, or a path that names the init folder)
        let rel = path.strip_prefix(self.env.dir_shown.as_str()).map(str::to_string).or_else(|| {
            let dir = match &self.env.dir {
                InitDir::Home(d) => format!("{}/", d.trim_end_matches('/')),
                InitDir::Data => String::new(),
            };
            (!dir.is_empty()).then(|| path.strip_prefix(dir.as_str()).map(str::to_string)).flatten()
        });
        let rel = match rel {
            Some(r) => r,
            None if !path.contains('/') && !path.starts_with('~') => path.clone(),
            None => return Err(warn(line, cformat!(tr("Not a file Grimacs can load: %s"), &path))),
        };
        let name = if rel.ends_with(".el") { rel } else { format!("{rel}.el") };
        if self.files.len() >= FILES_MAX {
            return Err(self.limit(line, "8 files"));
        }
        if self.depth >= FILES_MAX as u32 {
            return Err(self.limit(line, "8 files"));
        }
        match init_read(&self.env.dir, &name) {
            Ok(t) => {
                if self.bytes + t.text.len() > TOTAL_MAX {
                    return Err(self.limit(line, "1 MiB of init files"));
                }
                self.depth += 1;
                self.run_file(&name, t.real, t.stamp, &t.text);
                self.depth -= 1;
                Ok(())
            }
            Err(ReadFail::Missing) if noerror => Ok(()),
            Err(e) => {
                self.read_fail(&name, line, &e);
                Ok(())
            }
        }
    }

    // ---- the end ----

    /// The draft made into a Config: the names resolved, one binding per map and keys, the hooks' lists.
    fn compile(mut self) -> Config {
        let mut cfg = Config { env: self.env.clone(), vars: self.vars.clone(), ..Default::default() };
        // the commands, their steps' names resolved (a name that is no command leaves its command undefined)
        let mut cmds = std::mem::take(&mut self.d.cmds);
        let names: Vec<(String, bool)> = cmds.iter().map(|c| (c.name.clone(), c.interactive)).collect();
        let user_of = |n: &str| names.iter().rposition(|(m, _)| m == n);
        let mut errs: Vec<(Src, String, bool)> = Vec::new();
        for c in cmds.iter_mut() {
            for s in &mut c.body {
                if let Step::Call(n) = s {
                    if let Some(k) = user_of(n) {
                        *s = Step::User(k as u16);
                    } else if let Some(cmd) = cmd_by_name(n) {
                        *s = Step::Cmd(cmd, 1);
                    } else {
                        let x = Sexp::List(c.src.line, vec![Sexp::Sym(c.src.line, n.clone())]);
                        errs.push((c.src, cformat!(tr("In %s: not a step Grimacs runs: %s"), &c.name, &x.print(60)), true));
                        c.broken = true;
                    }
                }
            }
        }
        cfg.cmds = cmds;
        cfg.macros = std::mem::take(&mut self.d.macros);
        let failed = std::mem::take(&mut self.failed);
        let resolve = |cfg: &Config, def: &Def, line: u32, errs: &mut Vec<(Src, String, bool)>, src: Src| -> Option<Binding> {
            match def {
                Def::Nil => Some(Binding::Unbound),
                Def::Macro(_) | Def::Lambda(_) => None,
                Def::Name(n) => {
                    if let Some(i) = n.strip_prefix('\u{0}').and_then(|k| k.parse::<u16>().ok()) {
                        return Some(Binding::User(i));
                    }
                    if let Some(c) = cmd_by_name(n) {
                        return Some(Binding::Cmd(c));
                    }
                    match cfg.cmds.iter().rposition(|c| c.name == *n && !c.broken) {
                        Some(i) if cfg.cmds[i].interactive => Some(Binding::User(i as u16)),
                        Some(_) => {
                            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s names a function of the init
                            // file's without (interactive), which a key cannot run. Keep %s as it is.
                            errs.push((src, cformat!(tr("%s is not a command (no (interactive))"), n.as_str()), true));
                            None
                        }
                        None if cfg.cmds.iter().any(|c| c.name == *n) || failed.contains(n) => None,
                        None => {
                            // (a near name: a misspelling, an error; else a command Grimacs lacks, a note, its
                            // binding or hook skipped)
                            let near = did_you_mean(n).is_some();
                            let w = if near { Ld::not_command_text(n) } else { cformat!(tr("Not in Grimacs: %s"), n.as_str()) };
                            errs.push((src, w, near));
                            let _ = line;
                            None
                        }
                    }
                }
            }
        };
        // bindings: macros and lambdas made into commands, names resolved, the last per map and keys kept
        let binds = std::mem::take(&mut self.d.binds);
        let mut out: Vec<Bind> = Vec::new();
        for (map, keys, def, src) in binds {
            let to = match def {
                Def::Macro(keys) => {
                    cfg.macros.push(keys);
                    Some(Binding::Macro((cfg.macros.len() - 1) as u16))
                }
                Def::Lambda(c) => {
                    cfg.cmds.push(c);
                    Some(Binding::User((cfg.cmds.len() - 1) as u16))
                }
                d => resolve(&cfg, &d, src.line, &mut errs, src),
            };
            let (Some(to), Some(map)) = (to, map) else { continue };
            out.retain(|b| !(b.map == map && b.keys == keys));
            out.push(Bind { map, keys, to, src });
        }
        cfg.binds = out;
        for (c, def, src) in std::mem::take(&mut self.d.remaps) {
            let to = match def {
                Def::Macro(keys) => {
                    cfg.macros.push(keys);
                    Some(Binding::Macro((cfg.macros.len() - 1) as u16))
                }
                Def::Lambda(u) => {
                    cfg.cmds.push(u);
                    Some(Binding::User((cfg.cmds.len() - 1) as u16))
                }
                d => resolve(&cfg, &d, src.line, &mut errs, src),
            };
            if let Some(to) = to {
                cfg.remaps.retain(|(k, _, _)| *k != c);
                cfg.remaps.push((c, to, src));
            }
        }
        // hooks: added and removed in order
        for (h, def, add, src) in std::mem::take(&mut self.d.hooks) {
            let run = match resolve(&cfg, &def, src.line, &mut errs, src) {
                Some(Binding::Cmd(c)) => Run::Cmd(c),
                // (a hook runs a function of the user's with or without (interactive))
                Some(Binding::User(i)) => Run::User(i),
                _ => match &def {
                    Def::Name(n) => match cfg.cmds.iter().rposition(|c| c.name == *n && !c.broken) {
                        Some(i) => {
                            errs.retain(|(s, t, _)| !(*s == src && t.contains(n.as_str())));
                            Run::User(i as u16)
                        }
                        None => continue,
                    },
                    _ => continue,
                },
            };
            let list = match cfg.hooks.iter().position(|(k, _)| *k == h) {
                Some(i) => &mut cfg.hooks[i].1,
                None => {
                    cfg.hooks.push((h, Vec::new()));
                    &mut cfg.hooks.last_mut().unwrap().1
                }
            };
            list.retain(|r| *r != run);
            if add {
                list.push(run);
            }
        }
        cfg.wk = std::mem::take(&mut self.d.wk);
        cfg.modes = std::mem::take(&mut self.d.modes);
        cfg.uvars = std::mem::take(&mut self.d.uvars);
        cfg.files = std::mem::take(&mut self.files);
        let mut warnings = std::mem::take(&mut self.warnings);
        for (src, text, error) in errs {
            let file = cfg.file_name(src).to_string();
            // (a note once per file and text, as Ld::note says it)
            if !error && warnings.iter().any(|w| !w.error && w.file == file && w.text == text) {
                continue;
            }
            warnings.push(Warning { file, line: src.line, error, text });
        }
        // (by file, as they were read, and by line)
        let order = |w: &Warning| cfg.files.iter().position(|f| f.name == w.file).unwrap_or(usize::MAX);
        warnings.sort_by_key(|w| (order(w), w.line));
        cfg.warnings = warnings;
        cfg
    }

    fn not_command_text(name: &str) -> String {
        match did_you_mean(name) {
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: the first %s is a name the init file binds or runs
            // that is no command Grimacs has, the second a command Grimacs has that is spelled nearly so. Keep each
            // %s as it is.
            Some(near) => cformat!(tr("Not a command: %s. Did you mean %s?"), name, near),
            // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a name the init file binds or runs that is no
            // command Grimacs has. Keep %s as it is.
            None => cformat!(tr("Not a command: %s"), name),
        }
    }
}

/// A Binding back as the Def a loader on top of a config starts from.
fn def_of(b: &Binding, cfg: &Config) -> Def {
    match b {
        Binding::Cmd(c) => Def::Name(cmd_name(*c).to_string()),
        Binding::User(i) => match cfg.cmds.get(*i as usize) {
            Some(c) if c.name == "lambda" => Def::Lambda(c.clone()),
            Some(c) => Def::Name(c.name.clone()),
            None => Def::Nil,
        },
        Binding::Macro(i) => Def::Macro(cfg.macros.get(*i as usize).cloned().unwrap_or_default()),
        Binding::Unbound => Def::Nil,
    }
}

/// Commands that take a count: `(COMMAND N)` runs them N times.
fn counts(c: Cmd) -> bool {
    matches!(
        c,
        Cmd::CharFwd | Cmd::CharBack | Cmd::LineNext | Cmd::LinePrev | Cmd::WordFwd | Cmd::WordBack | Cmd::DeleteChar | Cmd::KillWord | Cmd::KillWordBack | Cmd::KillLine | Cmd::ScrollUp | Cmd::ScrollDown | Cmd::Undo | Cmd::Redo | Cmd::Yank
    )
}

/// Names Grimacs runs that M-x's table does not list (kill-emacs: a startup hook's refusal names it).
fn builtin_extra(name: &str) -> bool {
    matches!(name, "kill-emacs" | "lambda" | "kmacro")
}

/// A major mode's name (org-mode) as a map's mode.
fn mode_by_major(name: &str) -> Option<Mode> {
    Some(match name {
        "org-mode" => Mode::Org,
        "markdown-mode" => Mode::Markdown,
        "text-mode" => Mode::Text,
        "emacs-lisp-mode" => Mode::ELisp,
        "dired-mode" | "dread-mode" => Mode::Dired,
        "dashboard-mode" => Mode::Dashboard,
        _ => return None,
    })
}

/// fill-paragraph's line length: the init file's fill-column.
pub fn fill_column(cfg: &Config) -> usize {
    cfg.vars.fill_column
}

/// The variables of design 4.6.A (and the quiet ones): defvar leaves them, boundp is t for them.
const VARS: &[&str] = &[
    "auto-mode-alist", "auto-save-default", "auto-save-timeout", "auto-save-visited-interval", "auto-save-visited-mode",
    "backup-directory-alist", "corfu-auto", "corfu-auto-delay", "corfu-auto-prefix", "corfu-mode", "create-lockfiles",
    "default-directory", "evil-collection-magit-section-use-z-for-folds", "evil-collection-want-unimpaired-p",
    "evil-mode", "evil-shift-width", "evil-want-C-d-scroll", "evil-want-C-i-jump", "evil-want-C-u-delete",
    "evil-want-C-u-scroll", "evil-want-C-w-delete", "evil-want-Y-yank-to-eol", "fill-column", "global-corfu-mode",
    "grimacs-file-reach", "inhibit-splash-screen", "inhibit-startup-message", "inhibit-startup-screen",
    "initial-buffer-choice", "mac-command-modifier", "make-backup-files", "ns-command-modifier",
    "org-blank-before-new-entry", "org-pretty", "org-roam-completion-everywhere", "org-roam-dailies-directory",
    "org-roam-directory", "org-roam-extract-new-file-path", "org-roam-link-auto-replace", "org-roam-mode-sections",
    "org-roam-node-display-template", "org-startup-indented", "recentf-max-saved-items",
    "system-type", "use-short-answers", "user-emacs-directory", "user-full-name", "user-init-file", "user-mail-address", "which-key-idle-delay", "which-key-mode",
];

fn var_known(name: &str) -> bool {
    VARS.contains(&name)
}

/// Every variable C-h v lists: Grimacs's, then the user's.
pub fn var_names(cfg: &Config) -> Vec<String> {
    let mut v: Vec<String> = VARS.iter().map(|s| s.to_string()).collect();
    for (n, _) in &cfg.uvars {
        if !v.contains(n) {
            v.push(n.clone());
        }
    }
    v.sort();
    v
}

/// A variable's value now (C-h v, and the forms' own reads of it).
pub fn var_value(cfg: &Config, name: &str) -> Option<Val> {
    var_in(&cfg.vars, &cfg.uvars, &cfg.env, name)
}

fn var_in(v: &Vars, uvars: &[(String, Val)], env: &Env, name: &str) -> Option<Val> {
    let b = |x: bool| if x { Val::T } else { Val::Nil };
    let secs = |ms: u32| if ms % 1000 == 0 { Val::Int((ms / 1000) as i64) } else { Val::Float(ms as f64 / 1000.0) };
    Some(match name {
        "evil-mode" => b(v.evil.unwrap_or(false)),
        "evil-want-C-u-scroll" => b(v.evil_c_u_scroll),
        "evil-want-Y-yank-to-eol" => b(v.evil_y_eol),
        "evil-want-C-i-jump" => b(v.evil_c_i_jump),
        "evil-want-C-u-delete" => b(v.evil_c_u_delete),
        "evil-want-C-d-scroll" => b(v.evil_c_d_scroll),
        "evil-want-C-w-delete" => b(v.evil_c_w_delete),
        "evil-shift-width" => Val::Int(v.evil_shift_width as i64),
        "evil-collection-want-unimpaired-p" => b(v.evil_collection.unimpaired),
        "evil-collection-magit-section-use-z-for-folds" => b(v.evil_collection.z_folds),
        "which-key-mode" => b(v.which_key),
        "which-key-idle-delay" => Val::Float(v.wk_delay_ms as f64 / 1000.0),
        "org-pretty" => b(v.pretty.unwrap_or(true)),
        "auto-save-visited-mode" => b(v.auto_save_visited),
        "auto-save-visited-interval" => secs(v.auto_save_visited_ms),
        "auto-save-default" => b(v.auto_save_default),
        "auto-save-timeout" => secs(v.auto_save_timeout_ms),
        "make-backup-files" => b(v.backups),
        "backup-directory-alist" => match &v.backup_dir {
            None => Val::Nil,
            Some(d) => Val::Data(Sexp::List(0, vec![Sexp::Dotted(0, vec![Sexp::Str(0, ".".into())], Box::new(Sexp::Str(0, d.clone())))])),
        },
        "default-directory" => Val::Str(v.default_directory.clone().unwrap_or_else(|| if env.computer { "~/".into() } else { env.notes_shown.clone() })),
        "initial-buffer-choice" => match &v.initial {
            Initial::Dashboard => Val::Nil,
            Initial::Scratch => Val::T,
            Initial::Path(p) => Val::Str(p.clone()),
        },
        "inhibit-startup-screen" | "inhibit-startup-message" | "inhibit-splash-screen" => b(v.inhibit_startup),
        "recentf-max-saved-items" => Val::Int(v.recentf_max as i64),
        "fill-column" => Val::Int(v.fill_column as i64),
        "use-short-answers" => b(v.short_answers),
        "org-startup-indented" => b(v.startup_indented),
        "org-blank-before-new-entry" => {
            let word = |b: BlankBefore| match b {
                BlankBefore::Always => "t",
                BlankBefore::Never => "nil",
                BlankBefore::Auto => "auto",
            };
            let pair = |k: &str, b: BlankBefore| Sexp::Dotted(0, vec![Sexp::Sym(0, k.into())], Box::new(Sexp::Sym(0, word(b).into())));
            let nb = v.new_entry_blank;
            Val::Data(Sexp::List(0, vec![pair("heading", nb.heading), pair("plain-list-item", nb.item)]))
        }
        "mac-command-modifier" | "ns-command-modifier" => Val::Sym(
            match v.command_mod {
                CmdMod::Super => "super",
                CmdMod::Control => "control",
                CmdMod::Meta => "meta",
            }
            .into(),
        ),
        "grimacs-file-reach" => Val::Sym(if v.notes_only || !env.computer { "notes" } else { "home" }.into()),
        "org-roam-dailies-directory" => Val::Str(format!("{}/", v.dailies_dir)),
        "org-roam-directory" => Val::Str(env.notes_shown.clone()),
        "org-roam-extract-new-file-path" => Val::Str(v.extract_path.clone()),
        "org-roam-mode-sections" => {
            let item = |s: &RoamSection| match s {
                RoamSection::Backlinks { unique: true } => Sexp::List(0, vec![Sexp::Sym(0, s.name().into()), Sexp::Sym(0, ":unique".into()), Sexp::Sym(0, "t".into())]),
                _ => Sexp::Sym(0, s.name().into()),
            };
            match v.roam_sections.is_empty() {
                true => Val::Nil,
                false => Val::Data(Sexp::List(0, v.roam_sections.iter().map(item).collect())),
            }
        }
        "user-emacs-directory" => Val::Str(env.dir_shown.clone()),
        "user-init-file" => Val::Str(env.init_shown()),
        "system-type" => Val::Sym(env.system_type.into()),
        "user-full-name" => Val::Str(v.full_name.clone()),
        "org-roam-node-display-template" => Val::Str(v.node_template.text.clone()),
        "org-roam-link-auto-replace" => b(v.link_auto_replace),
        "global-corfu-mode" | "corfu-mode" => b(v.corfu),
        "corfu-auto" => b(v.corfu_auto),
        "corfu-auto-prefix" => Val::Int(v.corfu_auto_prefix as i64),
        "corfu-auto-delay" => secs(v.corfu_auto_delay_ms),
        "org-roam-completion-everywhere" => b(v.completion_everywhere),
        "user-mail-address" => Val::Str(v.mail.clone()),
        "create-lockfiles" => Val::Nil,
        "auto-mode-alist" => Val::Nil,
        n => return uvars.iter().rev().find(|(u, _)| u == n).map(|(_, x)| x.clone()),
    })
}

/// A value evaluated (design 4.6.C's values): at load, and when a step runs.
fn eval_in(v: &Vars, uvars: &[(String, Val)], env: &Env, x: &Sexp, depth: u32) -> R<Val> {
    let line = x.line();
    let no = |what: &str| {
        warn(line, cformat!(tr("Not in Grimacs: %s"), what))
    };
    if depth > 16 {
        return Err(no(&x.print(40)));
    }
    let string = |y: &Sexp| -> R<String> {
        match eval_in(v, uvars, env, y, depth + 1)? {
            Val::Str(s) => Ok(s),
            _ => Err(warn(line, cformat!(tr("%s wants a string."), &x.print(40)))),
        }
    };
    // (no value grows past a literal's limit: a string built from strings is checked as it grows)
    let too_long = || {
        // TRANSLATORS: a line of Grimacs's *Warnings* buffer: %s is a form of the init file whose string would be
        // longer than Grimacs takes (16 KiB). Keep %s as it is.
        warn(line, cformat!(tr("%s is too long"), &x.print(40)))
    };
    let capped = |s: String| if s.len() > crate::grimacsread::STRING_MAX { Err(too_long()) } else { Ok(Val::Str(s)) };
    Ok(match x {
        Sexp::Str(_, s) => Val::Str(s.clone()),
        Sexp::Int(_, n) | Sexp::Char(_, n) => Val::Int(*n),
        Sexp::Float(_, f) => Val::Float(*f),
        Sexp::Sym(_, s) => match s.as_str() {
            "nil" => Val::Nil,
            "t" => Val::T,
            k if k.starts_with(':') => Val::Sym(k.into()),
            n => var_in(v, uvars, env, n).ok_or_else(|| no(n))?,
        },
        Sexp::Quote(_, y) | Sexp::Function(_, y) | Sexp::Backquote(_, y) => {
            if quoted_has_unquote(y) {
                return Err(no(&x.print(40)));
            }
            match &**y {
                Sexp::Sym(_, s) if s == "nil" => Val::Nil,
                Sexp::Sym(_, s) if s == "t" => Val::T,
                Sexp::Sym(_, s) => Val::Sym(s.clone()),
                Sexp::Str(_, s) => Val::Str(s.clone()),
                Sexp::Int(_, n) => Val::Int(*n),
                Sexp::Float(_, f) => Val::Float(*f),
                Sexp::List(_, l) if l.is_empty() => Val::Nil,
                y => Val::Data(y.clone()),
            }
        }
        Sexp::Vector(..) | Sexp::Dotted(..) => Val::Data(x.clone()),
        Sexp::Unquote(..) => return Err(no(&x.print(40))),
        Sexp::List(_, items) => {
            let Some(h) = items.first().and_then(Sexp::sym) else { return Err(no(&x.print(40))) };
            let args = &items[1..];
            match h {
                "concat" => {
                    let mut s = String::new();
                    for a in args {
                        let p = string(a)?;
                        if s.len() + p.len() > crate::grimacsread::STRING_MAX {
                            return Err(too_long());
                        }
                        s.push_str(&p);
                    }
                    Val::Str(s)
                }
                "format-time-string" => {
                    let f = string(args.first().ok_or_else(|| no(h))?)?;
                    capped(format_time(&f, crate::light::sys_wall_clock()))?
                }
                "expand-file-name" => {
                    let name = string(args.first().ok_or_else(|| no(h))?)?;
                    let dir = match args.get(1) {
                        Some(d) => string(d)?,
                        None => match var_in(v, uvars, env, "default-directory") {
                            Some(Val::Str(d)) => d,
                            _ => String::new(),
                        },
                    };
                    capped(expand_name(&name, &dir))?
                }
                "file-name-concat" => {
                    let mut s = String::new();
                    for a in args {
                        let p = string(a)?;
                        if p.is_empty() {
                            continue;
                        }
                        if s.len() + p.len() + 1 > crate::grimacsread::STRING_MAX {
                            return Err(too_long());
                        }
                        if !s.is_empty() && !s.ends_with('/') {
                            s.push('/');
                        }
                        s.push_str(&p);
                    }
                    Val::Str(s)
                }
                "file-truename" | "identity" | "abbreviate-file-name" => eval_in(v, uvars, env, args.first().ok_or_else(|| no(h))?, depth + 1)?,
                "quote" => match args.first() {
                    Some(y) => eval_in(v, uvars, env, &Sexp::Quote(line, Box::new(y.clone())), depth + 1)?,
                    None => Val::Nil,
                },
                "function" => match args.first() {
                    Some(y) => eval_in(v, uvars, env, &Sexp::Function(line, Box::new(y.clone())), depth + 1)?,
                    None => Val::Nil,
                },
                _ => return Err(no(h)),
            }
        }
    })
}

/// Whether quoted data holds a `,` (a backquote that is no plain quote).
fn quoted_has_unquote(x: &Sexp) -> bool {
    match x {
        Sexp::Unquote(..) => true,
        Sexp::List(_, v) | Sexp::Vector(_, v) => v.iter().any(quoted_has_unquote),
        Sexp::Dotted(_, v, t) => v.iter().any(quoted_has_unquote) || quoted_has_unquote(t),
        Sexp::Quote(_, y) | Sexp::Function(_, y) | Sexp::Backquote(_, y) => quoted_has_unquote(y),
        _ => false,
    }
}

/// `(expand-file-name NAME DIR)`, lexically: an absolute NAME or one under `~` stands; else joined to DIR; `.` and
/// `..` folded.
pub fn expand_name(name: &str, dir: &str) -> String {
    let joined = if name.starts_with('/') || name == "~" || name.starts_with("~/") {
        name.to_string()
    } else if dir.is_empty() {
        name.to_string()
    } else {
        format!("{}/{name}", dir.trim_end_matches('/'))
    };
    let (root, rest) = match joined.strip_prefix("~/") {
        Some(r) => ("~/", r),
        None if joined == "~" => ("~", ""),
        None => match joined.strip_prefix('/') {
            Some(r) => ("/", r),
            None => ("", joined.as_str()),
        },
    };
    let mut parts: Vec<&str> = Vec::new();
    for p in rest.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let tail = if rest.ends_with('/') && !parts.is_empty() { "/" } else { "" };
    format!("{root}{}{tail}", parts.join("/"))
}

/// A step's value worked out when it runs, over the config in place.
pub fn value_now(cfg: &Config, x: &Sexp) -> Result<Val, Warn> {
    eval_in(&cfg.vars, &cfg.uvars, &cfg.env, x, 0)
}

/// A condition (design 4.6.E): system-type, display-graphic-p, grimacs-computer-p, featurep, fboundp, boundp, and
/// the logic and comparisons over them.
fn cond_in(ld: &Ld, x: &Sexp, depth: u32) -> R<bool> {
    let line = x.line();
    if depth > 16 {
        return Err(ld.bad_cond(line, x));
    }
    match x {
        Sexp::Sym(_, s) if s == "t" => return Ok(true),
        Sexp::Sym(_, s) if s == "nil" => return Ok(false),
        Sexp::Sym(_, s) => return ld.eval(x).map(|v| v.truthy()).map_err(|_| ld.bad_cond(line, &Sexp::Sym(line, s.clone()))),
        Sexp::Str(..) | Sexp::Int(..) | Sexp::Float(..) => return Ok(true),
        _ => {}
    }
    let items = x.items().ok_or_else(|| ld.bad_cond(line, x))?;
    let head = items.first().and_then(Sexp::sym).ok_or_else(|| ld.bad_cond(line, x))?;
    let args = &items[1..];
    let val = |y: &Sexp| ld.eval(y).map_err(|_| ld.bad_cond(line, x));
    let quoted_name = |y: Option<&Sexp>| y.map(Sexp::unquoted).and_then(Sexp::sym).map(str::to_string).ok_or_else(|| ld.bad_cond(line, x));
    Ok(match head {
        "display-graphic-p" => true,
        "grimacs-computer-p" => ld.env.computer,
        "featurep" => {
            let n = quoted_name(args.first())?;
            n == "grimacs" || PACKAGES.contains(&n.as_str())
        }
        "fboundp" | "commandp" => {
            let n = quoted_name(args.first())?;
            cmd_by_name(&n).is_some() || ld.d.cmds.iter().any(|c| c.name == n)
        }
        "boundp" => {
            let n = quoted_name(args.first())?;
            var_known(&n) || ld.d.uvars.iter().any(|(u, _)| *u == n)
        }
        "not" | "null" => !cond_in(ld, args.first().ok_or_else(|| ld.bad_cond(line, x))?, depth + 1)?,
        "and" => {
            for a in args {
                if !cond_in(ld, a, depth + 1)? {
                    return Ok(false);
                }
            }
            true
        }
        "or" => {
            for a in args {
                if cond_in(ld, a, depth + 1)? {
                    return Ok(true);
                }
            }
            false
        }
        "eq" | "eql" | "equal" | "string=" | "string-equal" => {
            let (a, b) = (args.first().ok_or_else(|| ld.bad_cond(line, x))?, args.get(1).ok_or_else(|| ld.bad_cond(line, x))?);
            let (a, b) = (val(a)?, val(b)?);
            match (head, &a, &b) {
                ("string=" | "string-equal", Val::Str(p), Val::Sym(q)) | ("string=" | "string-equal", Val::Sym(q), Val::Str(p)) => p == q,
                (_, Val::Int(p), Val::Float(q)) | (_, Val::Float(q), Val::Int(p)) => head == "equal" && *p as f64 == *q,
                _ => a == b,
            }
        }
        "memq" | "member" => {
            let a = val(args.first().ok_or_else(|| ld.bad_cond(line, x))?)?;
            let list = match val(args.get(1).ok_or_else(|| ld.bad_cond(line, x))?)? {
                Val::Data(Sexp::List(_, l)) => l,
                Val::Nil => Vec::new(),
                _ => return Err(ld.bad_cond(line, x)),
            };
            list.iter().any(|y| {
                let q = Sexp::Quote(line, Box::new(y.clone()));
                ld.eval(&q).is_ok_and(|v| v == a)
            })
        }
        _ => return Err(ld.bad_cond(line, x)),
    })
}

/// A time as format-time-string writes it, in local time: `%Y %y %m %d %e %H %M %S %a %A %b %B %j %F %T %R %%` (the
/// rest as written).
pub fn format_time(fmt: &str, t: i64) -> String {
    let tm = crate::util::local_tm(t);
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let day = DAYS[tm.tm_wday.rem_euclid(7) as usize];
    let month = MONTHS[tm.tm_mon.rem_euclid(12) as usize];
    let mut out = String::new();
    let mut it = fmt.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('Y') => out.push_str(&format!("{}", tm.tm_year + 1900)),
            Some('y') => out.push_str(&format!("{:02}", (tm.tm_year + 1900).rem_euclid(100))),
            Some('m') => out.push_str(&format!("{:02}", tm.tm_mon + 1)),
            Some('d') => out.push_str(&format!("{:02}", tm.tm_mday)),
            Some('e') => out.push_str(&format!("{:2}", tm.tm_mday)),
            Some('H') => out.push_str(&format!("{:02}", tm.tm_hour)),
            Some('M') => out.push_str(&format!("{:02}", tm.tm_min)),
            Some('S') => out.push_str(&format!("{:02}", tm.tm_sec)),
            Some('a') => out.push_str(&day[..3]),
            Some('A') => out.push_str(day),
            Some('b') => out.push_str(&month[..3]),
            Some('B') => out.push_str(month),
            Some('j') => out.push_str(&format!("{:03}", tm.tm_yday + 1)),
            Some('F') => out.push_str(&format!("{}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)),
            Some('T') => out.push_str(&format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)),
            Some('R') => out.push_str(&format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)),
            Some('%') => out.push('%'),
            Some(o) => {
                out.push('%');
                out.push(o);
            }
            None => out.push('%'),
        }
    }
    out
}

/// A command's name Grimacs has that is spelled nearly as `name` (an edit or two away), for did-you-mean.
pub fn did_you_mean(name: &str) -> Option<&'static str> {
    if name.len() < 4 {
        return None;
    }
    let mut best: Option<(usize, &'static str)> = None;
    for (n, _) in COMMANDS {
        let d = distance(name, n, 2);
        if d <= 2 && best.is_none_or(|(b, _)| d < b) {
            best = Some((d, n));
        }
    }
    best.map(|(_, n)| n)
}

/// The edit distance of two names, stopped past `max` (max + 1 then).
fn distance(a: &str, b: &str, max: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        let mut low = cur[0];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(cur[j] + 1);
            low = low.min(cur[j + 1]);
        }
        if low > max {
            return max + 1;
        }
        prev = cur;
    }
    prev[b.len()]
}

// ---- the starter ----

/// The init file C-c I opens when there is none (English, as Emacs's own files are): it loads with no warnings on
/// every machine, names no device, and its live lines change nothing visible but keys under `C-c` and a letter.
pub const STARTER: &str = r#";;; init.el --- Grimacs's init file  -*- lexical-binding: t -*-

;; Grimacs reads this file when it opens, as Emacs reads its init file.
;; Change it, then press C-c C-e to apply it.
;;
;; Lines starting with ;; are comments.  Remove the ;; in front of an
;; example to turn it on.
;;
;; A mistake never stops the rest: Grimacs skips that one form and lists
;; it in the *Warnings* buffer (C-x b *Warnings*) with its line number.
;; Forms Grimacs doesn't have are skipped and listed there too.
;;
;; Every form Grimacs reads, with an example of each:
;; https://github.com/grimoire-notes/grimoire-scribe/blob/main/docs/GRIMACS-INIT.md

;;;; Settings

;; Vim keys.  M-x evil-mode turns them on and off until the next start.
;; (evil-mode 1)

;; Seconds before the keys that can follow a prefix are shown.
(setq which-key-idle-delay 1.0)

;; Files outside Notes are written when you save them (C-x C-s), as in
;; Emacs.  This also writes them a few seconds after you stop typing:
;; (auto-save-visited-mode 1)

;; Where C-x C-f starts in a buffer that has no file.
;; (setq default-directory "~/Documents/")

;; Note titles pop up as you type inside [[ ]] (M-TAB shows them any time).
;; (setq corfu-auto t)
;; (global-corfu-mode)

;;;; Keys

;; C-c j: today's daily note, from any buffer.
(keymap-global-set "C-c j" #'org-roam-dailies-goto-today)

;; A key in Org buffers only.
;; (keymap-set org-mode-map "C-c t" #'org-todo)

;; With evil-mode on: a leader key, as Doom has SPC (standard Evil has
;; none until you set one), and <leader> n t in normal state opens today's
;; note too.
;; (evil-set-leader 'normal (kbd "SPC"))
(evil-define-key 'normal 'global (kbd "<leader>nt") #'org-roam-dailies-goto-today)

;; A name for a prefix, in the list of keys that can follow it.
(which-key-add-key-based-replacements "C-c n" "notes")

;;;; Commands of your own

;; A command made of other commands: M-x my/inbox, or C-c i.
(defun my/inbox ()
  "Open the inbox note in Notes and go to its end."
  (interactive)
  (find-file (expand-file-name "inbox.org" org-roam-directory))
  (end-of-buffer))
(keymap-global-set "C-c i" #'my/inbox)

;; A keyboard macro: the keys it presses, as C-h k names them.
(defalias 'my/kill-whole-line (kmacro "C-a C-k C-k"))

;;;; Hooks: commands run when something happens

;; Open today's daily note each time Grimacs starts.
;; (add-hook 'emacs-startup-hook #'org-roam-dailies-goto-today)

;;;; Only on some machines

;; (when (eq system-type 'darwin)            ; a Mac
;;   (setq mac-command-modifier 'control))   ; Command as Ctrl, not Super
;; (unless (grimacs-computer-p)              ; a reader or a tablet
;;   (setq which-key-idle-delay 2.0))
"#;

// ---- keys through the six levels ----

/// What a key sequence is, through the user's maps and the built-in tables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Cmd(Cmd),
    User(u16),
    Macro(u16),
    Prefix,
    Undefined,
}

/// The user's maps for a context, in their levels' order: 1 the evil state's for the mode, 2 the evil state's
/// global one, 3 the mode's, 4 the global map.
fn user_levels(ctx: Ctx) -> [Vec<MapKey>; 4] {
    let states: &[State] = match ctx.state {
        State::Normal => &[State::Normal, State::Motion],
        State::Visual => &[State::Visual, State::Motion],
        State::Insert => &[State::Insert],
        State::Emacs | State::Motion => &[],
    };
    let chain = ctx.mode.chain();
    [
        states.iter().flat_map(|&s| chain.iter().map(move |&m| (s, m))).collect(),
        states.iter().map(|&s| (s, Mode::Global)).collect(),
        chain.iter().map(|&m| (State::Emacs, m)).collect(),
        vec![(State::Emacs, Mode::Global)],
    ]
}

fn found_of(b: &Binding) -> Found {
    match b {
        Binding::Cmd(c) => Found::Cmd(*c),
        Binding::User(i) => Found::User(*i),
        Binding::Macro(i) => Found::Macro(*i),
        Binding::Unbound => Found::Undefined,
    }
}

/// Whether `key` is a leader key (evil-set-leader) in the context's evil state. A key set for normal state leads in
/// visual state too where Evil's visual and motion maps leave it unbound, as Evil's visual state reads the normal map
/// after them (C-SPC, not SPC).
pub fn is_leader(cfg: &Config, lead: u8, key: &str) -> bool {
    lead != 0
        && cfg.vars.leader.iter().any(|(bits, k)| {
            k == key && (bits & lead != 0 || (lead == LEAD_VISUAL && bits & LEAD_NORMAL != 0 && !crate::grimacsevil::evil_binds(key, true)))
        })
}

/// A key sequence as the tables keep it: the leader key typed where it leads (is_leader) is `<leader>`.
pub fn leader_seq(cfg: &Config, ctx: Ctx, seq: &str) -> String {
    let (first, rest) = seq.split_once(' ').map_or((seq, ""), |(f, r)| (f, r));
    if !cfg.vars.leader.is_empty() && is_leader(cfg, ctx.lead, first) {
        return if rest.is_empty() { LEADER_KEY.to_string() } else { format!("{LEADER_KEY} {rest}") };
    }
    seq.to_string()
}

/// A sequence of the user's under `<leader>` as Grimacs's own leader table (LEADER) writes it, `SPC` first. None
/// for any other.
fn leader_builtin(seq: &str) -> Option<String> {
    seq.strip_prefix(LEADER_KEY).filter(|r| r.is_empty() || r.starts_with(' ')).map(|r| format!("SPC{r}"))
}

/// Grimacs's own keys for a sequence: BINDINGS, and the leader's table only through `<leader>` (a SPC typed is no
/// leader unless evil-set-leader made it one).
fn builtin_lookup(seq: &str) -> crate::grimacskeys::Lookup {
    match leader_builtin(seq) {
        Some(s) => crate::grimacskeys::lookup(&s),
        None if seq == "SPC" || seq.starts_with("SPC ") => crate::grimacskeys::Lookup::Undefined,
        None => crate::grimacskeys::lookup(seq),
    }
}

/// What the init file binds `key` to in the evil state's own maps, the two levels before Emacs's maps (#610: a key
/// bound there is Evil's even with corfu's popup up): Some(true) a command, a macro or keys under it; Some(false)
/// nil, the key taken out of evil's map; None when the init file has it in none of them (or evil is off).
pub fn evil_state_bind(cfg: &Config, ctx: Ctx, key: &str) -> Option<bool> {
    let head = format!("{key} ");
    for level in user_levels(ctx).iter().take(2) {
        for map in level {
            if let Some(b) = cfg.binds.iter().find(|b| b.map == *map && b.keys == key) {
                return Some(b.to != Binding::Unbound);
            }
        }
        if cfg.binds.iter().any(|b| level.contains(&b.map) && b.keys.starts_with(&head) && b.to != Binding::Unbound) {
            return Some(true);
        }
    }
    None
}

/// A key sequence through the six levels (design 4.6.B): the first level with the keys bound (nil: undefined) or
/// with keys under them (a prefix) answers; then Grimacs's per-mode table, then BINDINGS and the leader's. A command
/// a `[remap]` names runs its replacement. The Src is where the user's binding was made.
pub fn lookup(cfg: &Config, ctx: Ctx, seq: &str) -> (Found, Option<Src>) {
    let seq = leader_seq(cfg, ctx, seq);
    let seq = seq.as_str();
    let head = format!("{seq} ");
    for level in user_levels(ctx) {
        for map in &level {
            if let Some(b) = cfg.binds.iter().find(|b| b.map == *map && b.keys == seq) {
                return (found_of(&b.to), Some(b.src));
            }
        }
        if cfg.binds.iter().any(|b| level.contains(&b.map) && b.keys.starts_with(&head) && b.to != Binding::Unbound) {
            return (Found::Prefix, None);
        }
    }
    let mut prefix = false;
    for &(m, keys, c) in MODE_KEYS {
        if ctx.mode.chain().contains(&m) {
            if keys == seq {
                return remapped(cfg, c);
            }
            prefix |= keys.starts_with(&head);
        }
    }
    match builtin_lookup(seq) {
        crate::grimacskeys::Lookup::Cmd(c) => remapped(cfg, c),
        crate::grimacskeys::Lookup::Prefix => (Found::Prefix, None),
        crate::grimacskeys::Lookup::Undefined if prefix => (Found::Prefix, None),
        crate::grimacskeys::Lookup::Undefined => (Found::Undefined, None),
    }
}

/// A built-in command, or what a `[remap]` puts in its place.
fn remapped(cfg: &Config, c: Cmd) -> (Found, Option<Src>) {
    match cfg.remaps.iter().find(|(k, _, _)| *k == c) {
        Some((_, b, src)) => (found_of(b), Some(*src)),
        None => (Found::Cmd(c), None),
    }
}

/// What a Found runs, by name (describe-key, which-key).
pub fn found_name(cfg: &Config, f: &Found) -> String {
    match f {
        Found::Cmd(c) => cmd_name(*c).to_string(),
        Found::User(i) => cfg.cmds.get(*i as usize).map_or_else(String::new, |c| c.name.clone()),
        Found::Macro(i) => format!("(kmacro \"{}\")", cfg.macros.get(*i as usize).map_or_else(String::new, |k| k.join(" "))),
        Found::Prefix | Found::Undefined => String::new(),
    }
}

/// which-key's label for keys in a context's maps (the first level that names them).
fn wk_label<'c>(cfg: &'c Config, ctx: Ctx, keys: &str) -> Option<&'c str> {
    for level in user_levels(ctx) {
        if let Some((_, _, l)) = cfg.wk.iter().rev().find(|(m, k, _)| level.contains(m) && k == keys) {
            return Some(l);
        }
    }
    None
}

/// which-key's rows for a prefix through the six levels: every key that may follow it, the user's labels on them.
pub fn which_key_rows(cfg: &Config, ctx: Ctx, prefix: &str) -> Vec<crate::grimacskeys::WkRow> {
    let typed = prefix;
    let prefix = leader_seq(cfg, ctx, prefix);
    let prefix = prefix.as_str();
    // (Grimacs's own rows: the leader's table only under `<leader>`)
    let builtin_rows = || match leader_builtin(prefix) {
        Some(p) => crate::grimacskeys::which_key_rows(&p),
        None if prefix == "SPC" || prefix.starts_with("SPC ") => Vec::new(),
        None => crate::grimacskeys::which_key_rows(prefix),
    };
    let head = format!("{prefix} ");
    let mut keys: Vec<String> = Vec::new();
    let mut add = |rest: &str| {
        let k = rest.split(' ').next().unwrap_or(rest).to_string();
        if !keys.contains(&k) {
            keys.push(k);
        }
    };
    for level in user_levels(ctx) {
        for b in cfg.binds.iter().filter(|b| level.contains(&b.map)) {
            if let Some(rest) = b.keys.strip_prefix(&head) {
                add(rest);
            }
        }
    }
    for &(m, k, _) in MODE_KEYS {
        if ctx.mode.chain().contains(&m) {
            if let Some(rest) = k.strip_prefix(&head) {
                add(rest);
            }
        }
    }
    for row in builtin_rows() {
        add(&row.key);
    }
    let built = builtin_rows();
    let mut rows = Vec::new();
    for k in keys {
        let seq = format!("{prefix} {k}");
        let (f, _) = lookup(cfg, ctx, &seq);
        let label = wk_label(cfg, ctx, &seq).or_else(|| wk_label(cfg, ctx, &format!("{typed} {k}")));
        let (desc, group) = match &f {
            Found::Undefined => continue,
            Found::Prefix => {
                let d = match label {
                    Some(l) if l.starts_with('+') => l.to_string(),
                    Some(l) => format!("+{l}"),
                    None => built.iter().find(|r| r.key == k && r.group).map_or_else(|| format!("+{k}"), |r| r.desc.clone()),
                };
                (d, true)
            }
            f => (label.map_or_else(|| found_name(cfg, f), str::to_string), false),
        };
        rows.push(crate::grimacskeys::WkRow { key: k, desc: wk_cut(&desc), group });
    }
    rows.sort_by_key(|r| (chord_held(&r.key), r.key.to_ascii_lowercase(), r.key.clone()));
    rows
}

/// describe-key's text through the six levels: "C-c j runs the command my/inbox (init.el:42)" for a binding of the
/// user's, as grimacskeys's text for a built-in one.
pub fn describe_key_text(cfg: &Config, ctx: Ctx, seq: &str) -> String {
    let (f, src) = lookup(cfg, ctx, seq);
    match f {
        Found::Prefix | Found::Undefined => cformat!(tr("%s is undefined"), seq),
        f => {
            let mut t = cformat!(tr("%s runs the command %s"), seq, &found_name(cfg, &f));
            if let Some(s) = src {
                t.push_str(&format!(" ({}:{})", cfg.file_name(s), s.line));
            }
            t
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Env {
        Env { computer: false, system_type: "gnu/linux", dir: InitDir::Data, dir_shown: "/grimacs/".into(), notes_shown: "/notes/".into() }
    }

    fn cenv() -> Env {
        Env { computer: true, system_type: "darwin", dir: InitDir::Home("/home/me/.grimacs.d".into()), dir_shown: "~/.grimacs.d/".into(), notes_shown: "~/grimoire/notes/".into() }
    }

    /// #565: on a computer org-roam-directory is kept for the next run's notes folder (no reach here to check it
    /// with: no warning); on a reader it stays a note.
    #[test]
    fn org_roam_directory_is_kept_on_a_computer() {
        let (c, w) = ld_in(&cenv(), "(setq org-roam-directory \"~/notes\")");
        assert_eq!((c.vars.roam_dir.as_deref(), w.len()), (Some("~/notes"), 0), "{w:?}");
        let (c, w) = ld("(setq org-roam-directory \"~/notes\")");
        assert_eq!((c.vars.roam_dir, w), (None, vec!["1: Grimacs keeps its notes in /notes/".to_string()]));
    }

    /// The config `text` gives on the reader's reach, and its warnings as `LINE: text` (errors marked `E`).
    fn ld(text: &str) -> (Config, Vec<String>) {
        ld_in(&env(), text)
    }

    /// #610: org-roam-node-display-template: a string, the manual's `(concat ... (propertize ... 'face 'org-tag))`,
    /// use-package's :custom; a function is a note (the rows stay `${title}`), a field Grimacs lacks a note too;
    /// C-h v prints the text.
    #[test]
    fn org_roam_node_display_template_is_read() {
        let (c, w) = ld("");
        assert!(w.is_empty() && c.vars.node_template.is_plain());
        assert_eq!(var_value(&c, "org-roam-node-display-template").map(|v| v.print()).as_deref(), Some("\"${title}\""));
        let (c, w) = ld("(setq org-roam-node-display-template (concat \"${title:*} \" (propertize \"${tags:10}\" 'face 'org-tag)))");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.vars.node_template, crate::roamdisplay::node_template(&[("${title:*} ".into(), false), ("${tags:10}".into(), true)]));
        let (c, w) = ld("(use-package org-roam :custom (org-roam-node-display-template \"${title} ${olp}\"))");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.vars.node_template.text, "${title} ${olp}");
        for f in ["#'my-format", "'my-format", "(lambda (node) (org-roam-node-title node))"] {
            let (c, w) = ld(&format!("(setq org-roam-node-display-template {f})"));
            assert_eq!(w, vec!["1: org-roam-node-display-template: a function is not carried; the rows show ${title}"], "{f}");
            assert!(c.vars.node_template.is_plain());
        }
        let (c, w) = ld("(setq org-roam-node-display-template \"${title} ${todo:4}\")");
        assert_eq!(w, vec!["1: Not in Grimacs: ${todo}"]);
        assert_eq!(c.vars.node_template.text, "${title} ${todo:4}");
        let (_, w) = ld("(setq org-roam-node-display-template 3)");
        assert_eq!(w, vec!["E1: org-roam-node-display-template wants a string."]);
    }

    /// #610: corfu as its README sets it up (setq, or use-package's :custom and :init), its auto prefix and delay,
    /// org-roam-completion-everywhere; off by default; C-h v prints them; the starter's lines are comments.
    #[test]
    fn corfu_and_completion_everywhere_are_read() {
        let (c, w) = ld("");
        assert!(w.is_empty());
        assert!(!c.vars.corfu && !c.vars.corfu_auto && !c.vars.completion_everywhere);
        assert_eq!((c.vars.corfu_auto_prefix, c.vars.corfu_auto_delay_ms), (3, 200));
        for text in ["(setq corfu-auto t)\n(global-corfu-mode)", "(use-package corfu\n  :custom (corfu-auto t)\n  :init (global-corfu-mode))", "(use-package corfu :custom ((corfu-auto t)) :hook (org-mode . corfu-mode))"] {
            let (c, w) = ld(text);
            assert!(w.is_empty(), "{text}: {w:?}");
            assert!(c.vars.corfu_auto, "{text}");
            assert!(c.vars.corfu, "{text}");
        }
        let (c, w) = ld("(global-corfu-mode 1)\n(setq corfu-auto-prefix 2 corfu-auto-delay 0.5 org-roam-completion-everywhere t)");
        assert!(w.is_empty(), "{w:?}");
        assert!(c.vars.corfu && c.vars.completion_everywhere);
        assert_eq!((c.vars.corfu_auto_prefix, c.vars.corfu_auto_delay_ms), (2, 500));
        assert_eq!(var_value(&c, "corfu-auto-delay").map(|v| v.print()).as_deref(), Some("0.5"));
        assert_eq!(var_value(&c, "global-corfu-mode"), Some(Val::T));
        let (c, _) = ld("(global-corfu-mode)\n(global-corfu-mode -1)");
        assert!(!c.vars.corfu);
        let (_, w) = ld("(setq corfu-auto-delay 20)");
        assert_eq!(w, vec!["E1: corfu-auto-delay is out of range (0 to 10)."]);
        let (c, _) = ld(STARTER);
        assert!(!c.vars.corfu && !c.vars.corfu_auto);
        assert!(STARTER.contains(";; (setq corfu-auto t)\n;; (global-corfu-mode)\n"));
    }

    /// #612: evil-collection's keys for the *org-roam* buffer, on as evil-collection-init turns them on: no argument
    /// (evil-collection-mode-list's modes, both by default), a mode, a list of modes (one as `(MODE FEATURE...)`),
    /// the setup functions, a hook; the list written out or with a mode taken out; the two variables its keys read.
    #[test]
    fn evil_collection_init_turns_its_modes_on() {
        let on = |t: &str| {
            let (c, w) = ld(t);
            assert!(w.is_empty(), "{t}: {w:?}");
            (c.vars.evil_collection.magit_section, c.vars.evil_collection.org_roam)
        };
        assert_eq!(on(""), (false, false));
        assert_eq!(on("(evil-collection-init)"), (true, true));
        assert_eq!(on("(evil-collection-init 'magit-section)"), (true, false));
        assert_eq!(on("(evil-collection-init '(dired (org-roam org-roam-mode)))"), (false, true));
        assert_eq!(on("(evil-collection-init (list 'magit-section 'org-roam))"), (true, true));
        assert_eq!(on("(evil-collection-init 'dired)"), (false, false));
        assert_eq!(on("(use-package evil-collection\n  :after evil\n  :config (evil-collection-init))"), (true, true));
        assert_eq!(on("(use-package evil-collection :init (evil-collection-init '(magit-section)))"), (true, false));
        assert_eq!(on("(with-eval-after-load 'org-roam (evil-collection-org-roam-setup))"), (false, true));
        assert_eq!(on("(add-hook 'after-init-hook #'evil-collection-init)"), (true, true));
        assert_eq!(on("(add-hook 'after-init-hook (lambda () (evil-collection-init 'org-roam)))"), (false, true));
        assert_eq!(on("(setq evil-collection-mode-list '(dired magit-section))\n(evil-collection-init)"), (true, false));
        assert_eq!(on("(setq evil-collection-mode-list (remove 'org-roam evil-collection-mode-list))\n(evil-collection-init)"), (true, false));
        let (c, w) = ld("(setq evil-collection-want-unimpaired-p nil evil-collection-magit-section-use-z-for-folds t)");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((c.vars.evil_collection.unimpaired, c.vars.evil_collection.z_folds), (false, true));
        assert_eq!(var_value(&c, "evil-collection-want-unimpaired-p").map(|v| v.print()).as_deref(), Some("nil"));
        let (_, w) = ld("(evil-collection-init \"x\")");
        assert_eq!(w.len(), 1, "{w:?}");
    }

    /// #570: org-blank-before-new-entry as Org reads it (a key left out is nil), C-h v printing it back; Grimacs's
    /// default is a blank line before every new item and `auto` before a heading.
    #[test]
    fn org_blank_before_new_entry_is_read_as_org_reads_it() {
        use BlankBefore::*;
        let (c, w) = ld("");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.vars.new_entry_blank, NewEntryBlank { heading: Auto, item: Always });
        assert_eq!(var_value(&c, "org-blank-before-new-entry").map(|v| v.print()).as_deref(), Some("((heading . auto) (plain-list-item . t))"));
        let (c, w) = ld("(setq org-blank-before-new-entry '((heading . t) (plain-list-item . auto)))");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.vars.new_entry_blank, NewEntryBlank { heading: Always, item: Auto });
        let (c, _) = ld("(setq org-blank-before-new-entry '((heading . t)))");
        assert_eq!(c.vars.new_entry_blank, NewEntryBlank { heading: Always, item: Never }, "a key left out is nil");
        let (c, _) = ld("(setq org-blank-before-new-entry nil)");
        assert_eq!(c.vars.new_entry_blank, NewEntryBlank { heading: Never, item: Never });
        let (c, w) = ld("(setq org-blank-before-new-entry '((heading . maybe)))");
        assert_eq!(w, vec!["E1: org-blank-before-new-entry takes one of: t, nil, auto"]);
        assert_eq!(c.vars.new_entry_blank, NewEntryBlank::default(), "a bad value leaves the default");
        let (_, w) = ld("(setq org-blank-before-new-entry 3)");
        assert_eq!(w, vec!["E1: org-blank-before-new-entry wants a list."]);
    }

    fn ld_in(e: &Env, text: &str) -> (Config, Vec<String>) {
        let cfg = load(e, Some(text));
        let w = cfg.warnings.iter().map(|w| format!("{}{}: {}", if w.error { "E" } else { "" }, w.line, w.text)).collect();
        (cfg, w)
    }

    const NORMAL: Ctx = Ctx { state: State::Normal, mode: Mode::Org, lead: LEAD_NORMAL };
    const EMACS_ORG: Ctx = Ctx { state: State::Emacs, mode: Mode::Org, lead: 0 };
    const EMACS_MD: Ctx = Ctx { state: State::Emacs, mode: Mode::Markdown, lead: 0 };
    const EMACS_EL: Ctx = Ctx { state: State::Emacs, mode: Mode::ELisp, lead: 0 };

    #[test]
    fn settings_of_every_kind_and_their_ranges() {
        let (c, w) = ld("(setq which-key-idle-delay 0.5)\n(setq-default auto-save-visited-interval 10)\n(setopt recentf-max-saved-items 50)\n(customize-set-variable 'default-directory \"~/Documents/\")\n(custom-set-variables '(make-backup-files nil))\n(defvar my/journal \"journal/\")\n(add-to-list 'auto-mode-alist '(\"\\\\.txt\\\\'\" . org-mode))\n(evil-mode 1)\n(which-key-mode -1)\n(auto-save-visited-mode 1)\n(org-pretty -1)\n(setq a-b 1 mac-command-modifier 'control)");
        assert_eq!(w, vec!["12: Not in Grimacs: a-b"]);
        let v = &c.vars;
        assert_eq!((v.wk_delay_ms, v.auto_save_visited_ms, v.recentf_max), (500, 10_000, 50));
        assert_eq!(v.default_directory.as_deref(), Some("~/Documents/"));
        assert!(!v.backups && !v.which_key && v.auto_save_visited);
        assert_eq!((v.evil, v.pretty, v.command_mod), (Some(true), Some(false), CmdMod::Control));
        assert_eq!(var_value(&c, "my/journal"), Some(Val::Str("journal/".into())));
        assert_eq!(c.mode_by_name("NOTES.TXT"), Some("Org"));
        // wrong types and ranges are errors that name the range, and nothing is clamped
        let (c, w) = ld("(setq which-key-idle-delay 11)\n(setq recentf-max-saved-items \"x\")\n(setq make-backup-files 2)\n(setq user-full-name 3)\n(setq mac-command-modifier 'hyper)\n(setq system-type 'darwin)\n(setq org-roam-directory \"~/org\")\n(setq dashboard-items '((recents . 5)))\n(setq dashboard-banner-logo-title \"x\")");
        assert_eq!(
            w,
            vec![
                "E1: which-key-idle-delay is out of range (0 to 10).",
                "E2: recentf-max-saved-items wants a number.",
                "E3: make-backup-files wants t or nil.",
                "E4: user-full-name wants a string.",
                "E5: mac-command-modifier takes one of: 'super, 'control, 'meta",
                "E6: system-type can't be bound",
                "7: Grimacs keeps its notes in /notes/",
                "8: Not in Grimacs: dashboard settings",
            ]
        );
        assert_eq!(c.vars.wk_delay_ms, 1000);
        // a setq with one bad pair sets none of them
        let (c, w) = ld("(setq which-key-idle-delay 2 recentf-max-saved-items 500)");
        assert_eq!(w, vec!["E1: recentf-max-saved-items is out of range (0 to 100)."]);
        assert_eq!(c.vars.wk_delay_ms, 1000);
        // backups, the initial buffer, the reach and the dailies
        let (c, w) = ld("(setq backup-directory-alist '((\".\" . \"~/.backups\")))\n(setq initial-buffer-choice t)\n(setq grimacs-file-reach 'notes)\n(setq org-roam-dailies-directory \"journal/\")\n(setq grimacs-file-reach 'home)\n(setq org-roam-dailies-directory \"../x/\")");
        assert_eq!(w, vec!["E5: grimacs-file-reach takes one of: 'notes", "E6: org-roam-dailies-directory is out of range (\"daily/\" to \"a/b/c/\")."]);
        assert_eq!(c.vars.backup_dir.as_deref(), Some("~/.backups"));
        assert_eq!((c.vars.initial.clone(), c.vars.notes_only, c.vars.dailies_dir.as_str()), (Initial::Scratch, true, "journal"));
        // a mode's arguments, as Emacs takes them from Lisp
        for (arg, on) in [("", true), (" 1", true), (" t", true), (" nil", true), (" 0", false), (" -1", false)] {
            let (c, _) = ld(&format!("(evil-mode{arg})"));
            assert_eq!(c.vars.evil, Some(on), "{arg}");
        }
        let (c, _) = ld("(which-key-mode 'toggle)");
        assert!(!c.vars.which_key);
        // nothing said: grimacs.ini's toggles stand
        let (c, _) = ld(";; empty");
        assert_eq!((c.vars.evil, c.vars.pretty), (None, None));
    }

    #[test]
    fn values_quiet_forms_and_pointer_notes() {
        let (c, w) = ld("(defvar my/dir (expand-file-name \"inbox.org\" org-roam-directory))\n(defvar my/conf (concat user-emacs-directory \"keys.el\"))\n(defvar my/p (file-name-concat \"a\" \"b/\" \"c.org\"))\n(require 'org)\n(package-initialize)\n(setq custom-file \"/tmp/x.el\")\n(defalias 'yes-or-no-p 'y-or-n-p)\n(load-theme 'modus-vivendi t)\n(set-face-attribute 'default nil :height 140)\n(map! :leader \"x\" #'foo)\n(doom-modeline-mode 1)\n(doom-modeline-mode 1)\n(menu-bar-mode -1)\n(add-to-list 'load-path \"~/lisp\")\n(find-file \"~/x.org\")\n(let ((a 1)) a)");
        assert_eq!(var_value(&c, "my/dir"), Some(Val::Str("/notes/inbox.org".into())));
        assert_eq!(var_value(&c, "my/conf"), Some(Val::Str("/grimacs/keys.el".into())));
        assert_eq!(var_value(&c, "my/p"), Some(Val::Str("a/b/c.org".into())));
        assert!(c.vars.short_answers);
        assert_eq!(
            w,
            vec!["8: Grimacs's font and size are in Settings", "10: Not in Grimacs: map!", "11: Not in Grimacs: doom-modeline-mode", "15: Not in Grimacs: find-file (initial-buffer-choice, emacs-startup-hook)", "16: Not in Grimacs: let"]
        );
        assert_eq!(expand_name("../x", "~/a/b/"), "~/a/x");
        assert_eq!(expand_name("/etc/x", "~/a"), "/etc/x");
        assert_eq!(expand_name("y/", "/notes"), "/notes/y/");
        assert_eq!(format_time("%%Y", 0), "%Y");
    }

    #[test]
    fn keys_in_every_map_and_the_lookup_order() {
        let (c, w) = ld("(keymap-global-set \"C-c j\" #'org-roam-dailies-goto-today)\n(global-set-key (kbd \"<f5>\") 'revert-buffer)\n(define-key global-map (kbd \"C-c k\") #'kill-buffer)\n(keymap-set org-mode-map \"C-c t\" #'org-todo)\n(define-key org-mode-map \"\\C-cy\" 'org-todo)\n(keymap-global-unset \"C-z\")\n(global-unset-key (kbd \"C-l\"))\n(keymap-global-set \"C-x C-b\" #'switch-to-buffer)\n(keymap-global-set \"s-k\" #'kill-buffer)\n(evil-define-key 'normal 'global (kbd \"<leader>fz\") #'find-file)\n(evil-define-key '(normal visual) org-mode-map (kbd \"gh\") #'org-metaleft)\n(evil-global-set-key 'normal (kbd \"gb\") #'switch-to-buffer)\n(define-key evil-normal-state-map (kbd \"C-u\") #'scroll-down-command)\n(keymap-set markdown-mode-map \"C-c t\" nil)\n(keymap-set text-mode-map \"C-c v\" #'yank)\n(evil-set-leader 'normal (kbd \"SPC\"))");
        assert!(w.is_empty(), "{w:?}");
        let f = |ctx: Ctx, s: &str| lookup(&c, ctx, s).0;
        assert_eq!(f(EMACS_ORG, "C-c j"), Found::Cmd(Cmd::DailyToday));
        assert_eq!(f(EMACS_ORG, "<f5>"), Found::Cmd(Cmd::Revert));
        assert_eq!(f(EMACS_ORG, "C-c t"), Found::Cmd(Cmd::Todo));
        assert_eq!(f(EMACS_MD, "C-c t"), Found::Undefined);
        assert_eq!(f(EMACS_ORG, "C-c y"), Found::Cmd(Cmd::Todo));
        assert_eq!(f(EMACS_MD, "C-c y"), Found::Undefined);
        assert_eq!(f(EMACS_ORG, "C-l"), Found::Undefined);
        assert_eq!(f(EMACS_ORG, "s-k"), Found::Cmd(Cmd::KillBuffer));
        assert_eq!(f(EMACS_MD, "C-c v"), Found::Cmd(Cmd::Yank));
        assert_eq!(f(EMACS_EL, "C-c v"), Found::Undefined);
        // the evil maps: the state's map for the mode, then its global one, then Emacs's
        assert_eq!(f(NORMAL, "SPC f z"), Found::Cmd(Cmd::FindFile));
        assert_eq!(f(NORMAL, "SPC f"), Found::Prefix);
        assert_eq!(f(NORMAL, "g h"), Found::Cmd(Cmd::MetaLeft));
        assert_eq!(f(Ctx { state: State::Visual, mode: Mode::Org, lead: LEAD_VISUAL }, "g h"), Found::Cmd(Cmd::MetaLeft));
        assert_eq!(f(Ctx { state: State::Normal, mode: Mode::Markdown, lead: LEAD_NORMAL }, "g h"), Found::Undefined);
        assert_eq!(f(Ctx { state: State::Normal, mode: Mode::Markdown, lead: LEAD_NORMAL }, "g b"), Found::Cmd(Cmd::SwitchBuffer));
        assert_eq!(f(NORMAL, "C-u"), Found::Cmd(Cmd::ScrollDown));
        assert_eq!(f(EMACS_ORG, "C-u"), Found::Undefined);
        assert_eq!(f(NORMAL, "C-c j"), Found::Cmd(Cmd::DailyToday));
        // the per-mode table: C-c C-e evaluates in Emacs-Lisp buffers, exports in Org ones, and is nothing elsewhere
        assert_eq!(f(EMACS_EL, "C-c C-e"), Found::Cmd(Cmd::EvalBuffer));
        assert_eq!(f(EMACS_ORG, "C-c C-e"), Found::Cmd(Cmd::Export));
        assert_eq!(f(EMACS_MD, "C-c C-e"), Found::Undefined);
        // describe-key and which-key tell it as it is
        assert_eq!(describe_key_text(&c, EMACS_ORG, "C-c j"), "C-c j runs the command org-roam-dailies-goto-today (init.el:1)");
        assert_eq!(describe_key_text(&c, EMACS_ORG, "C-x C-f"), "C-x C-f runs the command find-file");
        assert_eq!(describe_key_text(&c, EMACS_ORG, "C-z"), "C-z is undefined");
        let rows = which_key_rows(&c, EMACS_ORG, "C-c");
        assert!(rows.iter().any(|r| r.key == "j" && r.desc == "org-roam-dailies-goto-today"), "{rows:?}");
        assert!(rows.iter().any(|r| r.key == "t" && r.desc == "org-todo"));
        let md = which_key_rows(&c, EMACS_MD, "C-c");
        assert!(!md.iter().any(|r| r.key == "t"));
    }

    // Issue #607: no leader until evil-set-leader sets one, as in Evil; then the key (any one, in the states named:
    // a list, `motion` for normal and visual, nil for all) is `<leader>`, Doom's keys under it, and the user's
    // `<leader>` keys with them; a key set for normal state leads in visual state only where visual's keys leave it.
    #[test]
    fn evil_set_leader_as_evil_has_it() {
        let visual = Ctx { state: State::Visual, mode: Mode::Org, lead: LEAD_VISUAL };
        let insert = Ctx { state: State::Insert, mode: Mode::Org, lead: LEAD_INSERT };
        let (c, w) = ld("(evil-define-key 'normal 'global (kbd \"<leader>fz\") #'find-file)");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(lookup(&c, NORMAL, "SPC f f").0, Found::Undefined);
        assert_eq!(lookup(&c, NORMAL, "SPC").0, Found::Undefined);
        assert!(which_key_rows(&c, NORMAL, "SPC").is_empty());
        let (c, w) = ld("(evil-set-leader 'normal (kbd \"SPC\"))\n(evil-define-key 'normal 'global (kbd \"<leader>fz\") #'find-file)");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(lookup(&c, NORMAL, "SPC f f").0, Found::Cmd(Cmd::FindFile));
        assert_eq!(lookup(&c, NORMAL, "SPC f z").0, Found::Cmd(Cmd::FindFile));
        assert_eq!(lookup(&c, NORMAL, "SPC").0, Found::Prefix);
        assert_eq!(lookup(&c, visual, "SPC f f").0, Found::Undefined, "visual's SPC is evil-forward-char");
        assert_eq!(lookup(&c, EMACS_ORG, "SPC f f").0, Found::Undefined);
        assert!(which_key_rows(&c, NORMAL, "SPC").iter().any(|r| r.key == "f" && r.desc == "+file"));
        assert_eq!(describe_key_text(&c, NORMAL, "SPC f f"), "SPC f f runs the command find-file");
        let (c, w) = ld("(evil-set-leader '(normal visual) (kbd \",\"))\n(evil-set-leader nil (kbd \"C-SPC\"))\n(evil-set-leader 'normal (kbd \"SPC m\") t)");
        assert_eq!(w, vec!["3: Not in Grimacs: <localleader>"]);
        assert_eq!(lookup(&c, NORMAL, ", f f").0, Found::Cmd(Cmd::FindFile));
        assert_eq!(lookup(&c, visual, ", t e").0, Found::Cmd(Cmd::EvilMode));
        assert_eq!(lookup(&c, insert, "C-SPC b b").0, Found::Cmd(Cmd::SwitchBuffer));
        assert_eq!(lookup(&c, insert, ", f f").0, Found::Undefined);
        assert!(is_leader(&c, LEAD_EMACS, "C-SPC") && !is_leader(&c, LEAD_INSERT, ","));
        let (c, _) = ld("(evil-set-leader 'normal (kbd \"C-SPC\"))\n(evil-set-leader 'motion (kbd \"\\\\\"))");
        assert!(is_leader(&c, LEAD_VISUAL, "C-SPC"), "unbound in visual state: the normal map's");
        assert!(is_leader(&c, LEAD_VISUAL, "\\") && is_leader(&c, LEAD_NORMAL, "\\"));
        let (_, w) = ld("(evil-set-leader 'normal (kbd \"SPC SPC\"))\n(evil-set-leader 'normal (kbd \"C-g\"))");
        assert_eq!(w, vec!["1: Not in Grimacs: evil-set-leader SPC SPC", "E2: C-g can't be bound"]);
    }

    #[test]
    fn reserved_keys_prefixes_and_the_insert_rule() {
        let (c, w) = ld("(keymap-global-set \"C-g\" #'undo)\n(global-unset-key (kbd \"ESC\"))\n(keymap-global-set \"M-x\" #'find-file)\n(keymap-global-set \"C-x\" #'find-file)\n(keymap-global-set \"C-c n\" #'find-file)\n(evil-define-key 'normal 'global (kbd \"SPC\") #'find-file)\n(keymap-global-set \"C-x C-f x\" #'undo)\n(keymap-global-set \"C-c C-g\" #'undo)\n(define-key evil-insert-state-map \"jk\" #'evil-normal-state)\n(define-key evil-insert-state-map (kbd \"C-c a\") #'undo)\n(keymap-global-set \"C-c z b\" #'undo)\n(keymap-global-set \"C-c z\" #'undo)\n(keymap-global-set \"C-c 1 2 3 4 5 6 7\" #'undo)\n(keymap-global-set \"C-c <mouse-1>\" #'undo)\n(keymap-global-set \"C-M-x\" #'undo)");
        assert_eq!(
            w,
            vec![
                "E1: C-g can't be bound",
                "E2: ESC can't be bound",
                "E3: M-x can't be bound",
                "E4: C-x has keys under it: bind a key under it instead",
                "E5: C-c n has keys under it: bind a key under it instead",
                // (line 6: SPC in normal state is Evil's evil-forward-char, which the user may bind as in Evil; the
                // leader's table is `<leader>`'s, no prefix of SPC's)
                "E7: C-x C-f x can't be bound",
                "E8: C-c C-g can't be bound",
                "9: j k: keys in insert state start with C-, M- or a named key",
                "E12: C-c z has keys under it: bind a key under it instead",
                "E13: Not a key: C-c 1 2 3 4 5 6 7",
                "E14: Not a key: <mouse-1>",
                "15: Grimacs can't read C-M-x (no C-M- chords, F11 or F12): skipped",
            ]
        );
        assert_eq!(lookup(&c, Ctx { state: State::Insert, mode: Mode::Org, lead: LEAD_INSERT }, "C-c a").0, Found::Cmd(Cmd::Undo));
        assert_eq!(lookup(&c, EMACS_ORG, "C-g").0, Found::Cmd(Cmd::Quit));
        assert_eq!(lookup(&c, EMACS_ORG, "C-c z b").0, Found::Cmd(Cmd::Undo));
    }

    #[test]
    fn kbd_strings_vectors_and_chords_as_chord_of_names_them() {
        let k = |s: &str| kbd(s, true).unwrap().join(" ");
        assert_eq!(k("C-c j"), "C-c j");
        assert_eq!(k("C-x C-f"), "C-x C-f");
        assert_eq!(k("M-<"), "M-<");
        assert_eq!(k("C-S-a"), "C-S-a");
        assert_eq!(k("C-A"), "C-S-a");
        assert_eq!(k("S-a"), "A");
        assert_eq!(k("s-S-z"), "s-S-z");
        assert_eq!(k("S-s-z"), "s-S-z");
        assert_eq!(k("<return> <tab> <escape> <backspace> <delete>"), "RET TAB ESC DEL <deletechar>");
        assert_eq!(k("<f5> C-<f1> S-<f2>"), "<f5> C-<f1> S-<f2>");
        assert_eq!(k("M-<left>"), "M-<left>");
        // (`<leader>` is kept as itself: the key evil-set-leader names is looked up as it, SPC only once set so)
        assert_eq!(k("<leader>nt"), "<leader> n t");
        assert_eq!(k("gh"), "g h");
        assert_eq!(k("S-TAB"), "<backtab>");
        assert_eq!(k("C-SPC"), "C-SPC");
        assert!(kbd("<leader>x", false).is_err());
        assert!(kbd("H-x", false).is_err());
        assert_eq!(string_keys("\u{3}t"), Ok(vec!["C-c".to_string(), "t".to_string()]));
        assert_eq!(string_keys("\u{1b}x"), Ok(vec!["M-x".to_string()]));
        assert_eq!(string_keys("\u{1b}\u{1}"), Ok(vec!["C-M-a".to_string()]));
        assert_eq!(string_keys("\r\t\u{7f} "), Ok(vec!["RET".to_string(), "TAB".to_string(), "DEL".to_string(), "SPC".to_string()]));
        let v = |s: &str| match crate::grimacsread::read_one(s) {
            Some(Sexp::Vector(_, v)) => vector_keys(&v).map(|k| k.join(" ")),
            _ => Err(String::new()),
        };
        assert_eq!(v("[f5]"), Ok("<f5>".into()));
        assert_eq!(v("[?\\C-c ?t]"), Ok("C-c t".into()));
        assert_eq!(v("[?\\M-x]"), Ok("M-x".into()));
        assert_eq!(v("[return]"), Ok("RET".into()));
        // every chord chord_of names reads back the same through kbd
        for code in 1..120 {
            for mods in 0..16u32 {
                if let Some(ch) = crate::grimacskeys::chord_of(code, mods) {
                    assert_eq!(kbd(&ch, false).map(|v| v.join(" ")), Ok(ch.clone()), "{code} {mods}");
                }
            }
        }
    }

    #[test]
    fn which_key_labels_and_describe_key_with_lines() {
        let (c, w) = ld("(which-key-add-key-based-replacements \"C-c n\" \"notes\")\n(which-key-add-keymap-based-replacements org-mode-map \"C-c t\" \"todo\")\n(keymap-set org-mode-map \"C-c t\" #'org-todo)\n(keymap-global-set \"C-c z b\" #'undo)\n(which-key-add-key-based-replacements \"C-c z\" \"+apps\")");
        assert!(w.is_empty(), "{w:?}");
        let rows = which_key_rows(&c, EMACS_ORG, "C-c");
        let desc = |k: &str| rows.iter().find(|r| r.key == k).map(|r| (r.desc.clone(), r.group));
        assert_eq!(desc("n"), Some(("+notes".into(), true)));
        assert_eq!(desc("t"), Some(("todo".into(), false)));
        assert_eq!(desc("z"), Some(("+apps".into(), true)));
        assert_eq!(desc("d"), Some(("dashboard-open".into(), false)));
        let md = which_key_rows(&c, EMACS_MD, "C-c");
        assert_eq!(md.iter().find(|r| r.key == "n").map(|r| r.desc.as_str()), Some("+notes"));
        assert_eq!(describe_key_text(&c, EMACS_ORG, "C-c t"), "C-c t runs the command org-todo (init.el:3)");
    }

    #[test]
    fn defuns_aliases_macros_and_lambdas() {
        let text = "(defun my/inbox ()\n  \"Open the inbox note in Notes and go to its end.\"\n  (interactive)\n  (find-file (expand-file-name \"inbox.org\" org-roam-directory))\n  (end-of-buffer))\n(keymap-global-set \"C-c i\" #'my/inbox)\n(defalias 'my/save-all #'save-some-buffers)\n(defalias 'my/kill-whole-line (kmacro \"C-a C-k C-k\"))\n(fset 'my/top (kmacro \"M-<\"))\n(keymap-global-set \"C-c k\" (kmacro \"C-a C-k C-k\"))\n(keymap-global-set \"C-c y\" \"C-a C-SPC C-e M-w C-e RET C-y\")\n(keymap-global-set \"C-c t\" (lambda () (interactive) (find-file \"~/todo.org\")))\n(keymap-global-set \"C-c l\" #'my/later)\n(defun my/later () (interactive) (forward-line 3) (next-line 2))\n(defun my/helper () (message \"hi %s\" user-full-name))\n(keymap-global-set \"C-c h\" #'my/helper)\n(defun find-file () (interactive))\n(defalias 'save-buffer #'undo)\n(defun my/bad () (interactive) (let ((a 1)) a))\n(defun my/args (x) (interactive) x)\n(keymap-global-set \"C-c q\" #'org-todoo)\n(keymap-global-set \"C-c r\" #'magit-status)";
        let (c, w) = ld(text);
        assert_eq!(
            w,
            vec![
                "E14: In my/later: not a step Grimacs runs: (forward-line 3)",
                "E16: my/helper is not a command (no (interactive))",
                "E17: find-file is a built-in command",
                "E18: save-buffer is a built-in command",
                "E19: In my/bad: not a step Grimacs runs: (let ((a 1)) a)",
                "E20: In my/args: not a step Grimacs runs: (x)",
                "E21: Not a command: org-todoo. Did you mean org-todo?",
                "22: Not in Grimacs: magit-status",
            ]
        );
        let i = c.cmd("my/inbox").unwrap();
        let inbox = &c.cmds[i as usize];
        assert_eq!(inbox.doc, "Open the inbox note in Notes and go to its end.");
        assert!(inbox.interactive);
        assert!(matches!(inbox.body[0], Step::FindFile(_)));
        assert_eq!(inbox.body[1], Step::Cmd(Cmd::BufEnd, 1));
        assert_eq!(lookup(&c, EMACS_ORG, "C-c i").0, Found::User(i));
        let k = c.cmd("my/kill-whole-line").unwrap();
        let Step::Keys(m) = c.cmds[k as usize].body[0] else { panic!() };
        assert_eq!(c.macros[m as usize], vec!["C-a", "C-k", "C-k"]);
        assert!(matches!(lookup(&c, EMACS_ORG, "C-c k").0, Found::Macro(_)));
        assert!(matches!(lookup(&c, EMACS_ORG, "C-c y").0, Found::Macro(_)));
        assert!(matches!(lookup(&c, EMACS_ORG, "C-c t").0, Found::User(_)));
        assert_eq!(c.cmds[c.cmd("my/save-all").unwrap() as usize].body, vec![Step::Cmd(Cmd::SaveSome, 1)]);
        // M-x: the user's commands with their docstrings, each once
        let mx = c.mx();
        assert!(mx.contains(&("my/inbox".into(), "Open the inbox note in Notes and go to its end.".into())));
        assert!(mx.iter().any(|(n, _)| n == "my/top"));
        assert!(!mx.iter().any(|(n, _)| n == "lambda" || n == "my/helper" || n == "my/bad" || n == "my/later"));
        assert_eq!(lookup(&c, EMACS_ORG, "C-c q").0, Found::Undefined);
        assert_eq!(did_you_mean("org-todoo"), Some("org-todo"));
        assert_eq!(did_you_mean("zzzz-qqqq"), None);
    }

    #[test]
    fn hooks_and_their_guards() {
        let (c, w) = ld("(add-hook 'emacs-startup-hook #'org-roam-dailies-goto-today)\n(add-hook 'org-mode-hook #'my/org-setup)\n(defun my/org-setup () (message \"org\"))\n(add-hook 'after-save-hook (lambda () (message \"Saved\")))\n(add-hook 'org-mode-hook #'visual-line-mode)\n(add-hook 'after-init-hook #'save-buffers-kill-terminal)\n(add-hook 'emacs-startup-hook #'butterfly)\n(add-hook 'emacs-startup-hook 'kill-emacs)\n(add-hook 'magit-mode-hook #'foo)\n(add-hook 'find-file-hook #'my/org-setup)\n(remove-hook 'find-file-hook #'my/org-setup)");
        assert_eq!(w, vec!["E6: save-buffers-kill-terminal can't run at start", "E7: butterfly can't run at start", "E8: kill-emacs can't run at start", "9: Not in Grimacs: magit-mode-hook"]);
        assert_eq!(c.hook(HookId::EmacsStartup), &[Run::Cmd(Cmd::DailyToday)]);
        assert_eq!(c.hook(HookId::OrgMode), &[Run::User(c.cmd("my/org-setup").unwrap())]);
        assert_eq!(c.hook(HookId::AfterSave).len(), 1);
        assert!(c.hook(HookId::FindFile).is_empty());
        assert!(c.hook(HookId::AfterInit).is_empty());
        let many: String = (0..70).map(|i| format!("(add-hook 'find-file-hook (lambda () (message \"{i}\")))\n")).collect();
        let (c, w) = ld(&many);
        assert_eq!(c.hook(HookId::FindFile).len(), HOOK_MAX);
        assert_eq!(w, vec!["E65: Limit reached: 64 functions in a hook"]);
    }

    #[test]
    fn use_package_conditions_and_structure() {
        let text = "(use-package org-roam\n  :ensure t\n  :defer t\n  :custom (org-roam-dailies-directory \"journal/\")\n  :bind ((\"C-c n z\" . org-roam-buffer-toggle)\n         :map org-mode-map\n         (\"C-c n a\" . org-roam-alias-add))\n  :hook (org-mode . my/org-setup)\n  :config (which-key-add-key-based-replacements \"C-c n\" \"roam\"))\n(defun my/org-setup () (message \"x\"))\n(use-package magit :bind (\"C-x g\" . magit-status))\n(use-package evil :disabled :config (evil-mode 1))\n(use-package which-key :if (eq system-type 'darwin) :config (which-key-mode -1))\n(use-package which-key :when (grimacs-computer-p) :config (setq which-key-idle-delay 3))\n(use-package recentf :custom ((recentf-max-saved-items 40)) :mode (\"\\\\.text\\\\'\" . text-mode) :foo 1)\n(with-eval-after-load 'org (keymap-set org-mode-map \"C-c t\" #'org-todo))\n(when (eq system-type 'gnu/linux) (setq default-directory \"~/Documents/\"))\n(unless (grimacs-computer-p) (setq which-key-idle-delay 2.0))\n(if (display-graphic-p) (setq auto-save-timeout 50) (setq auto-save-timeout 60))\n(cond ((featurep 'grimacs) (setq use-short-answers t)))\n(progn (evil-mode 1) (which-key-mode 1))\n(when (buffer-modified-p) (evil-mode -1))\n(when (and (boundp 'evil-mode) (fboundp 'my/org-setup) (not (featurep 'magit)) (member system-type '(gnu/linux darwin))) (setq make-backup-files nil))\n(after! org (setq org-pretty nil))\n(eval-after-load 'org '(setq auto-save-default nil))";
        let (c, w) = ld(text);
        assert_eq!(w, vec!["11: Package magit is not in Grimacs; its block is skipped", "15: Not in Grimacs: :foo", "E22: Not a condition Grimacs knows: (buffer-modified-p)"]);
        assert_eq!(c.vars.dailies_dir, "journal");
        assert_eq!(lookup(&c, EMACS_ORG, "C-c n z").0, Found::Cmd(Cmd::RoamBuffer));
        assert_eq!(lookup(&c, EMACS_ORG, "C-c n a").0, Found::Cmd(Cmd::AliasAdd));
        assert_eq!(lookup(&c, EMACS_MD, "C-c n a").0, Found::Undefined);
        assert_eq!(c.hook(HookId::OrgMode).len(), 1);
        assert!(c.vars.which_key);
        assert_eq!(c.vars.recentf_max, 40);
        assert_eq!(c.mode_by_name("a.text"), Some("Text"));
        assert_eq!(lookup(&c, EMACS_ORG, "C-c t").0, Found::Cmd(Cmd::Todo));
        assert_eq!(c.vars.default_directory.as_deref(), Some("~/Documents/"));
        assert_eq!((c.vars.wk_delay_ms, c.vars.auto_save_timeout_ms), (2000, 50_000));
        assert!(c.vars.short_answers && c.vars.evil == Some(true) && !c.vars.backups);
        assert_eq!(c.vars.pretty, Some(false));
        assert!(!c.vars.auto_save_default);
        // on a computer that is a Mac
        let (c, w) = ld_in(&cenv(), "(use-package which-key :if (eq system-type 'darwin) :config (setq which-key-idle-delay 3))\n(use-package which-key :when (grimacs-computer-p) :custom (recentf-max-saved-items 30))");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((c.vars.wk_delay_ms, c.vars.recentf_max), (3000, 30));
    }

    #[test]
    fn each_definition_bound_gives_one_error() {
        let binds: String = (0..1005).map(|i| format!("(keymap-global-set \"C-c x {} {}\" #'undo)\n", i / 26 % 10, (b'a' + (i % 26) as u8) as char)).collect();
        let (c, w) = ld(&binds);
        assert_eq!(w.iter().filter(|x| x.contains("Limit reached")).count(), 1, "{w:?}");
        assert!(c.binds.len() <= BINDS_MAX);
        let cmds: String = (0..510).map(|i| format!("(defun my/c{i} () (interactive) (undo))\n")).collect();
        let (c, w) = ld(&cmds);
        assert_eq!(w, vec!["E501: Limit reached: 500 commands"]);
        assert_eq!(c.cmds.len(), CMDS_MAX);
        let steps: String = format!("(defun my/long () (interactive) {})\n(defun my/long2 () (interactive) {})", "(undo) ".repeat(70), "(undo) ".repeat(70));
        let (c, w) = ld(&steps);
        assert_eq!(w, vec!["E1: Limit reached: 64 steps in a command"]);
        assert!(c.cmd("my/long").is_none());
        let keys = format!("(defalias 'my/m (kmacro \"{}\"))", "a ".repeat(300));
        let (_, w) = ld(&keys);
        assert_eq!(w, vec!["E1: Limit reached: 256 keys in a macro"]);
    }

    #[test]
    fn read_errors_are_warnings_and_the_rest_still_applies() {
        let (c, w) = ld("(setq which-key-idle-delay 0.5\n(setq recentf-max-saved-items 30)\n(setq a \"open)\n(setq auto-save-timeout 40)\n)\n(evil-mode 1)\n");
        assert_eq!(w, vec!["E1: Unbalanced parentheses: skipped to line 2", "E3: String not closed: skipped to line 4", "E5: Unbalanced parentheses: skipped to line 6"]);
        assert_eq!((c.vars.recentf_max, c.vars.auto_save_timeout_ms, c.vars.evil), (30, 40_000, Some(true)));
        assert_eq!(c.vars.wk_delay_ms, 1000);
    }

    /// Inside a block each form counts on its own (emacs-F1): a refused key in use-package's :config skips that form,
    /// and (evil-mode 1) before it and the forms after it still apply; one :bind pair or :custom entry likewise; a
    /// :map Grimacs lacks skips its pairs only up to the next :map (emacs-F6).
    #[test]
    fn a_mistake_in_a_block_skips_that_form_only() {
        let (c, w) = ld("(use-package evil\n  :init (setq evil-want-keybinding nil)\n  :config (evil-mode 1)\n  (define-key evil-insert-state-map (kbd \"C-g\") 'evil-normal-state)\n  (setq which-key-idle-delay 3))\n(progn (setq recentf-max-saved-items 30)\n (setq recentf-max-saved-items 500)\n (setq auto-save-timeout 40))\n(with-eval-after-load 'org (keymap-global-set \"C-x\" #'undo) (keymap-global-set \"C-c u\" #'undo))");
        assert_eq!((c.vars.evil, c.vars.wk_delay_ms, c.vars.recentf_max, c.vars.auto_save_timeout_ms), (Some(true), 3000, 30, 40_000));
        assert_eq!(lookup(&c, EMACS_ORG, "C-c u").0, Found::Cmd(Cmd::Undo));
        let errors: Vec<&String> = w.iter().filter(|l| l.starts_with('E')).collect();
        assert_eq!(errors, vec!["E4: C-g can't be bound", "E7: recentf-max-saved-items is out of range (0 to 100).", "E9: C-x has keys under it: bind a key under it instead"], "{w:?}");
        let (c, w) = ld("(use-package org-roam\n  :custom ((recentf-max-saved-items 500) (which-key-idle-delay 2))\n  :bind ((\"C-c n z\" . org-roam-buffer-toggle)\n         :map vertico-map (\"C-j\" . vertico-next)\n         :map org-mode-map (\"C-g\" . org-todo) (\"C-c n a\" . org-roam-alias-add)))");
        assert_eq!(w, vec!["E1: recentf-max-saved-items is out of range (0 to 100).", "1: Not in Grimacs: vertico-map", "E1: C-g can't be bound"]);
        assert_eq!((c.vars.wk_delay_ms, c.vars.recentf_max), (2000, 20));
        assert_eq!(found_name(&c, &lookup(&c, EMACS_ORG, "C-c n z").0), "org-roam-buffer-toggle");
        assert_eq!(found_name(&c, &lookup(&c, EMACS_ORG, "C-c n a").0), "org-roam-alias-add");
        assert_eq!(lookup(&c, EMACS_MD, "C-c n a").0, Found::Undefined);
        assert_eq!(lookup(&c, EMACS_ORG, "C-j").0, lookup(&ld("").0, EMACS_ORG, "C-j").0);
    }

    /// A command Grimacs does not have is a note, its binding or hook skipped, and the file has no errors; a near
    /// name is an error that says what was meant (emacs-F2). A user's setq'd variable is kept for the forms after it
    /// (emacs-F9); a mode or value Grimacs lacks says what it takes (emacs-F7); require and the local leader are
    /// notes (emacs-F4, emacs-F5); evil-set-leader's key is any key, as in Evil.
    #[test]
    fn names_grimacs_lacks_are_notes_and_say_what_it_takes() {
        let (c, w) = ld("(use-package org-roam :bind ((\"C-c n g\" . org-roam-graph)))\n(add-hook 'before-save-hook #'delete-trailing-whitespace)\n(global-set-key (kbd \"C-c a\") 'org-clock-in)\n(keymap-global-set \"C-c f\" #'org-roam-node-fnd)\n(global-set-key (kbd \"C-c b\") 'org-clock-in)");
        assert_eq!(
            w,
            vec![
                "1: Not in Grimacs: org-roam-graph",
                "2: Not in Grimacs: delete-trailing-whitespace",
                "3: Not in Grimacs: org-clock-in",
                "E4: Not a command: org-roam-node-fnd. Did you mean org-roam-node-find?",
            ]
        );
        assert_eq!(c.errors(), 1);
        // (a binding skipped leaves the key's own: org-agenda)
        assert_eq!(lookup(&c, EMACS_ORG, "C-c a").0, Found::Cmd(Cmd::Agenda));
        let (c, w) = ld("(setq my-inbox \"~/inbox.org\")\n(keymap-global-set \"C-c o\" (lambda () (interactive) (find-file my-inbox)))\n(setq my-list '(1 2))");
        assert_eq!(w, vec!["1: Not in Grimacs: my-inbox", "3: Not in Grimacs: my-list"]);
        assert_eq!(var_value(&c, "my-inbox"), Some(Val::Str("~/inbox.org".into())));
        assert_eq!(c.errors(), 0);
        assert!(matches!(lookup(&c, EMACS_ORG, "C-c o").0, Found::User(_)), "{:?}", lookup(&c, EMACS_ORG, "C-c o").0);
        let (c, w) = ld("(add-to-list 'auto-mode-alist '(\"\\\\.py\\\\'\" . python-mode))\n(add-to-list 'auto-mode-alist '(\"\\\\.\\\\(md\\\\|txt\\\\)\\\\'\" . org-mode))\n(add-to-list 'auto-mode-alist '(\"\\\\.text\\\\'\" . text-mode))");
        assert_eq!(w, vec!["1: Not in Grimacs: python-mode", "E2: auto-mode-alist takes one of: \"\\\\.EXT\\\\'\""]);
        assert_eq!((c.mode_by_name("a.py"), c.mode_by_name("a.text")), (None, Some("Text")));
        let (_, w) = ld("(require 'org-roam)\n(require 'cl-lib)\n(require 'grimacs)\n(require 'init-evil)\n(evil-set-leader 'normal (kbd \"SPC\"))\n(evil-set-leader 'normal (kbd \",\"))\n(evil-set-leader 'normal (kbd \"SPC m\") t)");
        assert_eq!(
            w,
            vec![
                "4: Not in Grimacs: (require 'init-evil); (load \"init-evil\") loads a file of the init folder",
                "7: Not in Grimacs: <localleader>",
            ]
        );
    }

    /// No value grows past a literal's 16 KiB as the file is read, and the user variables hold at most 256 KiB, so
    /// a short file cannot ask for gigabytes (safety-platform-F1); each is one error and Grimacs still opens.
    #[test]
    fn values_and_variables_stay_within_their_limits() {
        let x = "x".repeat(16_000);
        let many = vec!["a"; 4095].join(" ");
        let days = "%A".repeat(8000);
        let text = format!("(defvar a \"{x}\")\n(defvar b (concat {many}))\n(defvar d (file-name-concat a a))\n(defvar e (expand-file-name a a))\n(defvar f (format-time-string \"{days}\"))");
        let (c, w) = ld(&text);
        assert_eq!(w.len(), 4, "{w:?}");
        assert!(w.iter().all(|l| l.starts_with('E') && l.ends_with("is too long")), "{w:?}");
        assert_eq!(var_value(&c, "a").map(|v| matches!(v, Val::Str(s) if s.len() == 16_000)), Some(true));
        assert_eq!(var_value(&c, "b"), None);
        // the variables' bytes: sixteen values of 16 KiB fit, the seventeenth is the limit, said once
        let text: String = (0..20).map(|i| format!("(setq v{i} \"{x}\")\n")).collect();
        let (c, w) = ld(&text);
        assert!(w.iter().any(|l| l == "E17: Limit reached: 256 KiB of variables"), "{w:?}");
        assert_eq!(w.iter().filter(|l| l.starts_with('E')).count(), 1, "{w:?}");
        assert!(var_value(&c, "v15").is_some() && var_value(&c, "v16").is_none());
    }

    #[test]
    fn the_starter_loads_with_no_warnings_on_both_reaches() {
        for e in [env(), cenv()] {
            let (c, w) = ld_in(&e, STARTER);
            assert!(w.is_empty(), "{w:?}");
            assert_eq!(lookup(&c, EMACS_ORG, "C-c j").0, Found::Cmd(Cmd::DailyToday));
            // (its evil-set-leader is commented out: SPC is no leader, as in standard Evil, until the user sets one)
            assert_eq!(lookup(&c, NORMAL, "SPC n t").0, Found::Undefined);
            let (c2, _) = ld_in(&e, &STARTER.replace(";; (evil-set-leader", "(evil-set-leader"));
            assert_eq!(lookup(&c2, NORMAL, "SPC n t").0, Found::Cmd(Cmd::DailyToday));
            assert!(matches!(lookup(&c, EMACS_MD, "C-c i").0, Found::User(_)));
            assert!(c.cmd("my/kill-whole-line").is_some());
            assert_eq!(c.vars.wk_delay_ms, 1000);
            assert_eq!(c.vars.evil, None);
            // (it names no device)
            for word in ["Kindle", "kindle", "Scribe", "iPad", "iPhone", "Mac "] {
                assert!(!STARTER.contains(word), "{word}");
            }
        }
        // the inbox command's path is Notes' on both
        let (c, _) = ld(STARTER);
        let Step::FindFile(x) = &c.cmds[c.cmd("my/inbox").unwrap() as usize].body[0] else { panic!() };
        assert_eq!(value_now(&c, x), Ok(Val::Str("/notes/inbox.org".into())));
        let (c, _) = ld_in(&cenv(), STARTER);
        let Step::FindFile(x) = &c.cmds[c.cmd("my/inbox").unwrap() as usize].body[0] else { panic!() };
        assert_eq!(value_now(&c, x), Ok(Val::Str("~/grimoire/notes/inbox.org".into())));
    }

    #[test]
    fn forms_on_top_of_a_config() {
        let (base, _) = ld("(keymap-global-set \"C-c j\" #'undo)\n(setq which-key-idle-delay 0.5)");
        let (c, w) = load_on_top(&base, "*scratch*", "(setq recentf-max-saved-items 9)");
        assert!(w.is_empty());
        assert_eq!((c.vars.recentf_max, c.vars.wk_delay_ms), (9, 500));
        assert_eq!(lookup(&c, EMACS_ORG, "C-c j").0, Found::Cmd(Cmd::Undo));
        let (_, w) = load_on_top(&base, "*scratch*", "(setq recentf-max-saved-items -1)");
        assert_eq!(w.len(), 1);
    }
}
