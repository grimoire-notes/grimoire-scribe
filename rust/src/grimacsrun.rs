//! Grimacs's init file at run time (Rust only, Grimacs, issue #548; docs/GRIMACS.md 2.12): the config loaded and put
//! in place whole, the commands of the user's run as steps, keyboard macros played at the chord layer, the hooks, and
//! the commands that open, apply and describe the init file.
//!
//! - Steps run in order, as if typed. A step that opens the minibuffer (a command that asks) leaves the steps after it
//!   waiting for the answer; C-g drops them.
//! - A macro's keys go through the same dispatch typed keys reach (grimacs::key_chord), a key's code found again from
//!   its chord's name. A macro stops at a key that fails, and never answers a y-or-n or yes-or-no question: the
//!   question waits for the person and the macro stops there.
//! - A hook never runs inside itself; the startup hooks run once, and a command that leaves Grimacs is refused there.

use std::collections::VecDeque;
use std::rc::Rc;

use crate::cformat;
use crate::gfile::FileReach;
use crate::grimacs::{self as g, cur, echo, st, Ask, Kind, Loc};
use crate::grimacscmd::{self as cmd, Place};
use crate::grimacsinit::{self as gi, Binding, Config, Ctx, Found, HookId, Mode, Run, State, Step, Val};
use crate::grimacskeys::{cmd_name, Cmd};
use crate::grimacsmini::Cand;
use crate::grimacsread::Sexp;
use crate::i18n::tr;
use crate::prelude::*;
use crate::textview::{Dialect, EditKey};

/// Commands calling commands (and hooks inside steps) at most so deep.
pub const DEPTH_MAX: u32 = 16;
/// The most steps one run takes, keys played included.
pub const RUN_MAX: u32 = 10_000;
/// The most keys one keystroke plays in all, and macros playing macros at most so deep.
pub const PLAYED_MAX: u32 = 4096;
pub const MACROS_DEEP_MAX: u32 = 4;

/// What waits to run.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Step(Step),
    /// a macro's key
    Key(String),
    /// a hook's functions are done
    HookEnd(HookId),
    /// the startup hooks are done
    StartEnd,
    /// a macro's keys are done
    MacroEnd,
}

/// The runner's state (GrimacsState.run).
#[derive(Default)]
pub(crate) struct Runner {
    /// the items a prompt left waiting for its answer
    queue: VecDeque<Item>,
    /// the hooks whose functions are running (none runs inside itself)
    hooks: Vec<HookId>,
    /// the startup hooks' functions are running
    starting: bool,
    /// steps taken and keys played since the keystroke or answer that started them
    count: u32,
    played: u32,
    depth: u32,
    macros: u32,
    /// the key just played failed (undefined, read only, a failed search)
    pub failed: bool,
    /// a run's limit was said already
    said: bool,
}

thread_local! {
    /// grimacs-file-reach 'notes: C-x C-f and dread narrowed to Notes on a computer.
    static NARROW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The machine's reach for C-x C-f, dread and the steps that visit: the platform's, narrowed to Notes alone when the
/// init file says `(setq grimacs-file-reach 'notes)`.
pub(crate) fn far() -> Option<&'static dyn FileReach> {
    crate::light::files_reach().filter(|_| !NARROW.with(|n| n.get()))
}

// ---- loading ----

/// The init file read at Grimacs's first open in a run (after grimacs.ini), its startup hooks run and
/// initial-buffer-choice shown; at a later open, read again when one of its files changed (no startup hooks then).
pub(crate) fn config_enter(a: &mut App) {
    if !st(a).config_read {
        st(a).config_read = true;
        let t0 = std::time::Instant::now();
        let cfg = gi::load(&gi::Env::now(), None);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let bytes: u64 = cfg.files.iter().map(|f| f.stamp.0).sum();
        qlog!("grimacs: init file read in %.1f ms (%d files, %d bytes)", ms, cfg.files.len() as i32, bytes as i64);
        let errors = cfg.errors() > 0;
        put(a, cfg);
        if errors {
            errors_echo(a);
        }
        initial_buffer(a);
        st(a).run.starting = true;
        let mut items: VecDeque<Item> = VecDeque::new();
        for h in [HookId::AfterInit, HookId::EmacsStartup] {
            items.extend(hook_items(a, h));
        }
        items.push_back(Item::StartEnd);
        exec_top(a, items);
        return;
    }
    if changed(&st(a).config) {
        let cfg = gi::load(&gi::Env::now(), None);
        let errors = cfg.errors() > 0;
        put(a, cfg);
        if errors {
            errors_echo(a);
        }
    }
}

/// Whether a file a config read (or init.el, missing then) is not as it was.
fn changed(cfg: &Config) -> bool {
    if !cfg.found {
        return gi::init_path(&cfg.env.dir, "init.el").is_some_and(|p| crate::gfile::stamp(&p) != (0, 0, 0));
    }
    cfg.files.iter().any(|f| !f.real.is_empty() && crate::gfile::stamp(&f.real) != f.stamp)
}

/// A config put in place in one assignment, and what its variables set taken on: evil mode and org-pretty (the
/// init file's, else grimacs.ini's), the backups, the recent list's length, the reach.
pub(crate) fn put(a: &mut App, cfg: Config) {
    let evil = cfg.vars.evil.unwrap_or(st(a).ini.evil);
    let plain = cfg.vars.pretty.map_or(st(a).ini.plain, |p| !p);
    let backups = g::Backups { on: cfg.vars.backups, dir: cfg.vars.backup_dir.as_deref().and_then(backup_dir) };
    NARROW.with(|n| n.set(cfg.env.computer && cfg.vars.notes_only));
    let max = cfg.vars.recentf_max;
    let s = st(a);
    s.backups = backups;
    s.ini.recent.truncate(max);
    s.config = Rc::new(cfg);
    crate::grimacsevil::evil_set(a, evil);
    cmd::pretty_set(a, !plain);
    // (*Warnings* kept as the config says: made when there is something to say, as Emacs's is)
    let text = warnings_text(&st(a).config);
    match g::buf_index(a, "*Warnings*") {
        Some(i) => st(a).bufs[i].doc = crate::textview::TextDoc::new(&text, Dialect::Fixed, true),
        None if !text.is_empty() => {
            st(a).bufs.push(g::Buffer { name: "*Warnings*".into(), kind: Kind::Warnings, doc: crate::textview::TextDoc::new(&text, Dialect::Fixed, true), ..Default::default() });
        }
        None => {}
    }
}

/// backup-directory-alist's folder as a real path (on a computer; `~` expanded).
fn backup_dir(d: &str) -> Option<String> {
    let r = crate::light::files_reach()?;
    crate::gfile::expand(d, r.home(), r).ok()
}

/// `%s has errors (C-x b *Warnings*)`.
fn errors_echo(a: &mut App) {
    let f = st(a).config.env.init_shown();
    // TRANSLATORS: Grimacs's echo area when the init file has errors (the forms with them were skipped): %s is the
    // init file's path; C-x b *Warnings* is how to see them (keep it as it is). One line of about 1700 px at 44 px.
    echo(a, &cformat!(tr("%s has errors (C-x b *Warnings*)"), f.as_str()));
}

/// initial-buffer-choice (and inhibit-startup-screen) at the first open.
fn initial_buffer(a: &mut App) {
    let v = st(a).config.vars.clone();
    match v.initial {
        gi::Initial::Path(p) => {
            let p = Sexp::Str(0, p);
            find_file_step(a, &p);
        }
        gi::Initial::Scratch => cmd::show(a, 1),
        gi::Initial::Dashboard if v.inhibit_startup => cmd::show(a, 1),
        gi::Initial::Dashboard => {}
    }
}

/// The init file's buffer: the init file read from its text, or another Emacs-Lisp buffer's forms on top of the
/// config. None for a buffer that is neither.
fn buffer_source(a: &mut App) -> Option<(bool, String, String)> {
    let dir = st(a).config.env.dir.clone();
    let b = cur(a);
    if b.kind != Kind::File || b.mode != "Emacs-Lisp" {
        return None;
    }
    let init = match (&b.loc, &dir) {
        (Loc::Config(n), gi::InitDir::Data) => n == "init.el",
        (Loc::File { real, .. }, gi::InitDir::Home(_)) => gi::init_path(&dir, "init.el").is_some_and(|p| p == *real),
        _ => false,
    };
    Some((init, b.name.clone(), b.doc.buf.text().to_string()))
}

/// C-c C-e, M-x eval-buffer: in the init file's buffer, the defaults then its text (saved or not) and what it loads,
/// as a fresh start gives without the startup hooks; in another Emacs-Lisp buffer, its forms on top, for this session.
pub(crate) fn eval_buffer(a: &mut App) {
    let Some((init, name, text)) = buffer_source(a) else {
        no_lisp(a);
        return;
    };
    let (cfg, errors) = if init {
        let cfg = gi::load(&gi::Env::now(), Some(&text));
        let e = cfg.errors();
        (cfg, e)
    } else {
        let base = st(a).config.clone();
        let (cfg, new) = gi::load_on_top(&base, &name, &text);
        let e = new.iter().filter(|w| w.error).count();
        (cfg, e)
    };
    put(a, cfg);
    let shown = if init { st(a).config.env.init_shown() } else { name };
    loaded_echo(a, &shown, errors);
}

/// `Loaded %s`, or the errors' line with *Warnings* shown.
fn loaded_echo(a: &mut App, shown: &str, errors: usize) {
    if errors > 0 {
        warnings_show(a);
        // (the same line as at a start, the file named as it was applied)
        echo(a, &cformat!(tr("%s has errors (C-x b *Warnings*)"), shown));
        return;
    }
    // TRANSLATORS: Grimacs's echo area after C-c C-e (eval-buffer) applied the init file (or another Emacs-Lisp
    // buffer) without errors: %s is its path or name. One line of about 1200 px at 44 px.
    echo(a, &cformat!(tr("Loaded %s"), shown));
}

/// The line kept for a form that is no init-file form (C-x C-e on `(+ 1 2)`, M-: on anything Grimacs lacks).
pub(crate) fn no_lisp(a: &mut App) {
    // TRANSLATORS: Grimacs's echo area for C-x C-e and M-: (Emacs's eval keys) on a form that is no init-file form:
    // Grimacs has no Lisp, and a joke on writing by hand. One line of about 1000 px at 44 px.
    echo(a, tr("Grimacs has no Lisp. Try the pen."));
}

/// C-x C-e: the form before point applied on top, its result in the echo.
pub(crate) fn eval_last_sexp(a: &mut App) {
    let b = cur(a);
    let text = b.doc.buf.text();
    let at = b.doc.buf.caret();
    let Some(start) = crate::grimacsread::last_sexp_start(text, at) else {
        no_lisp(a);
        return;
    };
    let form = text[start..at].to_string();
    let name = cur(a).name.clone();
    eval_text(a, &name, &form);
}

/// M-: (eval-expression): `Eval: ` reads one form, applied on top as C-x C-e applies one.
pub(crate) fn eval_expression(a: &mut App) {
    // TRANSLATORS: Grimacs's M-: prompt (eval-expression, Emacs's word): one init-file form follows it, applied at
    // once. About 300 px at 44 px.
    cmd::open_mini(a, Ask::Eval, tr("Eval: "), "", Vec::new(), false);
}

/// M-:'s answer.
pub(crate) fn eval_answer(a: &mut App, text: &str) {
    eval_text(a, "*Minibuf*", text);
}

/// One form's text applied on top of the config: `=> value` in the echo, its error, or the no-Lisp line for a form
/// that is none of the init file's.
fn eval_text(a: &mut App, name: &str, text: &str) {
    let Some(form) = crate::grimacsread::read_one(text) else {
        no_lisp(a);
        return;
    };
    // a variable alone: its value
    if let Sexp::Sym(_, v) = &form {
        match gi::var_value(&st(a).config, v) {
            Some(val) => echo(a, &format!("=> {}", val.print())),
            None => no_lisp(a),
        }
        return;
    }
    let base = st(a).config.clone();
    let (cfg, new) = gi::load_on_top(&base, name, text);
    let head = form.head().unwrap_or("");
    let alien = cformat!(tr("Not in Grimacs: %s"), head);
    if form.items().is_none() || new.iter().any(|w| !w.error && w.text == alien) {
        no_lisp(a);
        return;
    }
    if let Some(w) = new.iter().find(|w| w.error).or_else(|| new.first()) {
        let t = w.text.clone();
        put(a, cfg);
        echo(a, &t);
        return;
    }
    let items = form.items().unwrap_or(&[]).to_vec();
    put(a, cfg);
    let result = result_of(a, head, &items);
    echo(a, &result);
}

/// What C-x C-e's echo says for a form applied: the value a setting has now, the key's command, the name defined.
fn result_of(a: &mut App, head: &str, items: &[Sexp]) -> String {
    let cfg = st(a).config.clone();
    let arrow = |v: String| format!("=> {v}");
    match head {
        "setq" | "setq-default" | "setopt" => {
            let name = items.len().checked_sub(2).and_then(|k| items.get(k - k % 2 + 1)).and_then(Sexp::sym).unwrap_or("");
            arrow(gi::var_value(&cfg, name).map_or_else(|| "nil".into(), |v| v.print()))
        }
        "customize-set-variable" | "set" | "defvar" | "defconst" | "defcustom" => {
            let name = items.get(1).map(Sexp::unquoted).and_then(Sexp::sym).unwrap_or("");
            arrow(gi::var_value(&cfg, name).map_or_else(|| "nil".into(), |v| v.print()))
        }
        "defun" | "defalias" | "fset" => arrow(items.get(1).map(Sexp::unquoted).and_then(Sexp::sym).unwrap_or("nil").to_string()),
        "keymap-global-set" | "global-set-key" | "keymap-set" | "define-key" | "evil-define-key" | "evil-global-set-key" => {
            let k = if matches!(head, "keymap-set" | "define-key" | "evil-global-set-key") { 2 } else if head == "evil-define-key" { 3 } else { 1 };
            let keys = items.get(k).and_then(|x| match x {
                Sexp::Str(_, s) => gi::kbd(s, true).ok(),
                Sexp::List(_, v) => v.get(1).and_then(Sexp::str).and_then(|s| gi::kbd(s, true).ok()),
                _ => None,
            });
            match keys {
                Some(keys) => {
                    let ctx = ctx_of(a);
                    let ctx = if head.starts_with("evil-") { Ctx { state: State::Normal, lead: gi::LEAD_NORMAL, ..ctx } } else { ctx };
                    gi::describe_key_text(&cfg, ctx, &keys.join(" "))
                }
                None => arrow("t".into()),
            }
        }
        "evil-mode" | "which-key-mode" | "org-pretty" | "auto-save-visited-mode" | "global-corfu-mode" | "corfu-mode" => arrow(gi::var_value(&cfg, head).map_or_else(|| "nil".into(), |v| v.print())),
        _ => arrow("t".into()),
    }
}

// ---- *Warnings* ----

/// The *Warnings* buffer's text: `Errors in %s` and the error lines, `Not in Grimacs (skipped)` and the notes; each
/// line `FILE:LINE: text`; at most WARNINGS_SHOWN lines, then how many more.
pub(crate) fn warnings_text(cfg: &Config) -> String {
    let mut out = String::new();
    let mut shown = 0;
    let mut more = 0;
    for errors in [true, false] {
        let list: Vec<&gi::Warning> = cfg.warnings.iter().filter(|w| w.error == errors).collect();
        if list.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        let head = if errors {
            // TRANSLATORS: the *Warnings* buffer's first header (Emacs's words): %s is the init file's path; the
            // lines under it are its errors, each `FILE:LINE: text`. About 1200 px at 44 px.
            cformat!(tr("Errors in %s"), cfg.env.init_shown().as_str())
        } else {
            // TRANSLATORS: the *Warnings* buffer's second header: the lines under it name what the init file uses that
            // Grimacs does not have, each skipped. About 1000 px at 44 px.
            tr("Not in Grimacs (skipped)").to_string()
        };
        out.push_str(&head);
        out.push('\n');
        for w in list {
            if shown >= gi::WARNINGS_SHOWN {
                more += 1;
                continue;
            }
            shown += 1;
            out.push_str(&format!("{}:{}: {}\n", w.file, w.line, w.text));
        }
    }
    if more > 0 {
        out.push_str(&format!("... (+{more})\n"));
    }
    out
}

/// *Warnings* made again from the config and shown.
pub(crate) fn warnings_show(a: &mut App) {
    let text = warnings_text(&st(a).config);
    cmd::special(a, Kind::Warnings, "*Warnings*", &text, Dialect::Fixed);
}

/// *Warnings*' own keys with nothing pending: RET visits the line's file at its line, g reads the init file again, n
/// and p move a line, q buries it. True when one took the key.
pub(crate) fn warnings_key(a: &mut App, ch: &str) -> bool {
    match ch {
        "RET" => {
            let b = cur(a);
            let text = b.doc.buf.text();
            let at = b.doc.buf.caret();
            let start = text[..at].rfind('\n').map_or(0, |k| k + 1);
            let line = text[start..].split('\n').next().unwrap_or("").to_string();
            warning_visit(a, &line);
            true
        }
        "g" => {
            let cfg = gi::load(&gi::Env::now(), None);
            let errors = cfg.errors();
            put(a, cfg);
            let text = warnings_text(&st(a).config);
            cmd::special(a, Kind::Warnings, "*Warnings*", &text, Dialect::Fixed);
            let shown = st(a).config.env.init_shown();
            loaded_echo(a, &shown, errors);
            true
        }
        "n" | "p" => {
            let key = if ch == "n" { EditKey::Down(false) } else { EditKey::Up(false) };
            g::edit(a, key, now_ms());
            true
        }
        _ => false,
    }
}

/// A *Warnings* line's file visited at its line (`keys.el:12: ...`).
fn warning_visit(a: &mut App, line: &str) {
    let mut parts = line.splitn(3, ':');
    let (Some(file), Some(n)) = (parts.next(), parts.next().and_then(|n| n.trim().parse::<u32>().ok())) else { return };
    let place = Place::Search(n.max(1).to_string());
    open_init_file(a, file, place);
}

// ---- the init file's buffer ----

/// C-c I, M-x find-user-init-file, SPC f P, the dashboard's fourth item: init.el visited; a missing one is the
/// starter, marked modified.
pub(crate) fn find_init(a: &mut App) {
    open_init_file(a, "init.el", Place::Keep);
}

/// A file of the init folder visited (init.el's starter when it is missing).
fn open_init_file(a: &mut App, file: &str, place: Place) {
    let dir = st(a).config.env.dir.clone();
    let opened = match (&dir, crate::light::files_reach()) {
        (gi::InitDir::Home(d), Some(r)) => {
            let shown = format!("{}/{file}", crate::gfile::abbreviate(d, r).trim_end_matches('/'));
            cmd::visit_init_file(a, &shown, place)
        }
        _ => cmd::visit_config(a, file, place),
    };
    if !opened {
        return;
    }
    let b = cur(a);
    if file == "init.el" && b.stamp == (0, 0, 0) && b.doc.buf.len() == 0 && !b.dirty {
        let text = gi::STARTER;
        let d = &mut b.doc;
        d.buf.set_caret(0, false);
        d.buf.replace_selection(text);
        d.buf.set_caret(0, false);
        d.hist.seal();
        b.dirty = true;
        b.edited_at = now_ms() | 1;
        g::redraw(a);
        // TRANSLATORS: Grimacs's echo area when C-c I opens an init file that is not there yet: a starter's text is
        // in the buffer (unsaved); C-c C-e applies it. One line of about 1300 px at 44 px.
        echo(a, tr("A starter init file. C-c C-e applies it."));
    }
}

/// `Wrote %s (C-c C-e applies it)` for a save of an init-folder file, else None.
pub(crate) fn wrote_text(a: &mut App, i: usize, shown: &str) -> Option<String> {
    let s = st(a);
    let ours = match (&s.bufs[i].loc, &s.config.env.dir) {
        (Loc::Config(_), _) => true,
        (Loc::File { real, .. }, gi::InitDir::Home(d)) => {
            let r = crate::light::files_reach()?;
            let folder = r.canonical(d).unwrap_or_else(|| d.clone());
            crate::gfile::strip_folder(real, &folder, r.fold_case()).is_some_and(|rest| !rest.is_empty() && rest.ends_with(".el"))
        }
        _ => false,
    };
    // TRANSLATORS: Grimacs's echo area after C-x C-s on a file of the init folder: %s is its path; C-c C-e applies
    // the change now (else it applies at the next start). One line of about 1500 px at 44 px.
    ours.then(|| cformat!(tr("Wrote %s (C-c C-e applies it)"), shown))
}

/// What M-x evil-mode and M-x org-pretty add to their echo when the init file sets the variable too.
pub(crate) fn sets_again(a: &mut App, var: &str) -> String {
    let v = &st(a).config.vars;
    let set = match var {
        "evil-mode" => v.evil.is_some(),
        "org-pretty" => v.pretty.is_some(),
        _ => false,
    };
    if !set {
        return String::new();
    }
    // TRANSLATORS: added after "Evil mode enabled" (and the like) when the init file sets that mode too: the toggle
    // lasts until the next start. Keep the parentheses. About 1100 px at 44 px.
    format!(" {}", tr("(your init file sets it again at the next start)"))
}

// ---- C-h v ----

/// C-h v (describe-variable): a variable's name read, its value in the echo.
pub(crate) fn describe_variable(a: &mut App) {
    let names = gi::var_names(&st(a).config);
    let cands = names.into_iter().enumerate().map(|(i, n)| Cand { text: n, note: String::new(), arg: i }).collect();
    // TRANSLATORS: Grimacs's C-h v prompt (describe-variable, Emacs's words): a variable's name follows it. About 700
    // px at 44 px.
    cmd::open_mini(a, Ask::DescribeVar, tr("Describe variable: "), "", cands, false);
}

/// C-h v's answer: `%s's value is %s`.
pub(crate) fn describe_variable_answer(a: &mut App, name: &str) {
    let name = name.trim();
    match gi::var_value(&st(a).config, name) {
        // TRANSLATORS: Grimacs's echo area after C-h v (Emacs's words): the first %s is a variable's name, the second
        // its value as Lisp writes it ("1.0", "t", "\"~/\""). One line of about 1500 px at 44 px.
        Some(v) => echo(a, &cformat!(tr("%s's value is %s"), name, v.print().as_str())),
        None => echo(a, &cformat!(tr("Not in Grimacs: %s"), name)),
    }
}

// ---- keys ----

/// mac-command-modifier, where system-type is darwin: Command (Meta here, Emacs's `s-`) held as Ctrl or as Alt
/// (Emacs's Meta) instead.
pub(crate) fn command_mods(a: &mut App, mods: u32) -> u32 {
    command_mods_on(crate::light::sys_system_type(), st(a).config.vars.command_mod, mods)
}

/// command_mods for a system-type and a mac-command-modifier.
fn command_mods_on(system_type: &str, command_mod: gi::CmdMod, mods: u32) -> u32 {
    let to = match command_mod {
        gi::CmdMod::Super => return mods,
        gi::CmdMod::Control => KEYMOD_CTRL,
        gi::CmdMod::Meta => KEYMOD_ALT,
    };
    if mods & KEYMOD_META as u32 == 0 || system_type != "darwin" {
        return mods;
    }
    (mods & !(KEYMOD_META as u32)) | to as u32
}

/// Where a key is looked up now: evil's state (Emacs's while evil mode is off, and in evil's Emacs state; insert's
/// in replace state) and the buffer's mode.
pub(crate) fn ctx_of(a: &mut App) -> Ctx {
    use crate::grimacsevil::State as E;
    let s = st(a);
    let (state, lead) = if !s.evil.on {
        (State::Emacs, 0)
    } else {
        match s.evil.state {
            E::Normal => (State::Normal, gi::LEAD_NORMAL),
            E::Insert => (State::Insert, gi::LEAD_INSERT),
            E::Visual => (State::Visual, gi::LEAD_VISUAL),
            E::Replace => (State::Insert, gi::LEAD_REPLACE),
            E::Emacs => (State::Emacs, gi::LEAD_EMACS),
        }
    };
    if s.mini.open {
        return Ctx { state: State::Emacs, mode: Mode::Minibuffer, lead: 0 };
    }
    let b = cur(a);
    let mode = match b.kind {
        Kind::Dashboard => Mode::Dashboard,
        Kind::Dread => Mode::Dired,
        Kind::File => match g::mode_name(b) {
            "Org" => Mode::Org,
            "Markdown" => Mode::Markdown,
            "Text" => Mode::Text,
            "Emacs-Lisp" => Mode::ELisp,
            _ => Mode::Fundamental,
        },
        _ => Mode::Fundamental,
    };
    Ctx { state, mode, lead }
}

/// A key sequence looked up through the six levels in the context now.
pub(crate) fn lookup(a: &mut App, seq: &str) -> Found {
    let ctx = ctx_of(a);
    gi::lookup(&st(a).config, ctx, seq).0
}

/// Whether a plain key (no Ctrl or Alt) with nothing pending is the user's: bound, or a prefix, in a user map.
pub(crate) fn user_plain(a: &mut App, ch: &str) -> bool {
    if st(a).config.binds.is_empty() {
        return false;
    }
    let ctx = ctx_of(a);
    let cfg = st(a).config.clone();
    let (f, src) = gi::lookup(&cfg, ctx, ch);
    match f {
        Found::Prefix => cfg.binds.iter().any(|b| b.keys.starts_with(&format!("{ch} "))),
        Found::Undefined => false,
        _ => src.is_some(),
    }
}

/// What a key bound runs: a built-in command, a command of the user's, a macro.
pub(crate) fn run_found(a: &mut App, f: Found) {
    match f {
        Found::Cmd(c) => cmd::run(a, c),
        Found::User(i) => run_top(a, Step::User(i)),
        Found::Macro(m) => run_top(a, Step::Keys(m)),
        Found::Prefix | Found::Undefined => {}
    }
}

/// Evil's normal and visual state with nothing pending: a key of the user's evil maps (`g h`, `C-u`) runs its command;
/// a prefix of theirs waits; a sequence that leaves their maps is played again into evil's own keys. True when it
/// took the key. Sequences under the leader key are the leader's (evil_key starts it, seq_key looks them up).
pub(crate) fn user_evil_key(a: &mut App, ch: &str, t: u32) -> bool {
    use crate::grimacsevil::State as E;
    let s = st(a);
    if !s.evil.on || !matches!(s.evil.state, E::Normal | E::Visual) || !s.evil.keys.is_empty() || s.config.binds.is_empty() {
        return false;
    }
    let pending = std::mem::take(&mut s.user_keys);
    if pending.is_empty() && (!s.prefix.is_empty() || s.wk.is_some() || ch == "ESC" || ch == "C-g") {
        return false;
    }
    if pending.is_empty() {
        let ctx = ctx_of(a);
        if gi::is_leader(&st(a).config, ctx.lead, ch) {
            return false;
        }
    }
    let mut keys = pending.clone();
    keys.push(ch.to_string());
    let seq = keys.join(" ");
    let ctx = ctx_of(a);
    let cfg = st(a).config.clone();
    let evil_maps = |b: &gi::Bind| b.map.0 != State::Emacs && b.map.0 != State::Insert;
    let bound = cfg.binds.iter().find(|b| evil_maps(b) && b.keys == seq).is_some();
    let under = cfg.binds.iter().any(|b| evil_maps(b) && b.keys.starts_with(&format!("{seq} ")) && b.to != Binding::Unbound);
    if bound || under {
        match gi::lookup(&cfg, ctx, &seq) {
            (Found::Prefix, _) => {
                st(a).user_keys = keys;
                st(a).echo = format!("{seq}-");
                return true;
            }
            (Found::Undefined, _) if pending.is_empty() => return false,
            (f, _) if f != Found::Undefined => {
                run_found(a, f);
                return true;
            }
            _ => {}
        }
    }
    if pending.is_empty() {
        return false;
    }
    // (left the user's maps: the keys played into evil's own grammar)
    for k in keys {
        if !crate::grimacsevil::evil_key(a, &k, t) {
            g::key_chord(a, Some(k.clone()), code_of(&k).map_or(0, |c| c.0), code_of(&k).map_or(0, |c| c.1), t);
        }
    }
    true
}

// ---- running steps ----

/// One step run from a key or M-x: the run's counts start again.
pub(crate) fn run_top(a: &mut App, step: Step) {
    let r = &mut st(a).run;
    r.count = 0;
    r.played = 0;
    r.said = false;
    let mut items = VecDeque::new();
    items.push_back(Item::Step(step));
    exec_top(a, items);
}

fn exec_top(a: &mut App, items: VecDeque<Item>) {
    let left = exec(a, items);
    if !left.is_empty() {
        let q = &mut st(a).run.queue;
        for it in left.into_iter().rev() {
            q.push_front(it);
        }
    }
}

/// The minibuffer closed: on an answer the steps waiting for it go on; on C-g they are dropped.
pub(crate) fn after_mini(a: &mut App, quit: bool) {
    if st(a).run.queue.is_empty() {
        return;
    }
    if quit {
        drop_all(a);
        return;
    }
    if st(a).mini.open {
        return;
    }
    let items = std::mem::take(&mut st(a).run.queue);
    let r = &mut st(a).run;
    r.count = 0;
    r.played = 0;
    exec_top(a, items);
}

/// Everything waiting dropped (C-g, a limit, a macro at a question).
fn drop_all(a: &mut App) {
    let r = &mut st(a).run;
    r.queue.clear();
    r.hooks.clear();
    r.starting = false;
    r.macros = 0;
}

/// A limit of a run reached: said once, and everything waiting dropped.
fn run_limit(a: &mut App, what: &str) {
    drop_all(a);
    if !std::mem::replace(&mut st(a).run.said, true) {
        echo(a, &cformat!(tr("Limit reached: %s"), what));
    }
}

/// Items run in order now. What a prompt leaves waiting comes back, to wait in the queue for its answer.
fn exec(a: &mut App, mut items: VecDeque<Item>) -> VecDeque<Item> {
    while let Some(it) = items.pop_front() {
        let (open, question) = {
            let m = &st(a).mini;
            (m.open, m.open && (m.yn || m.yes_no))
        };
        if open {
            match it {
                // (a macro never answers a question: it stops, and the question waits for the person)
                Item::Key(_) if question => {
                    drop_all(a);
                    return VecDeque::new();
                }
                Item::Key(_) | Item::HookEnd(_) | Item::StartEnd | Item::MacroEnd => {}
                Item::Step(_) => {
                    items.push_front(it);
                    return items;
                }
            }
        }
        let r = &mut st(a).run;
        r.count += 1;
        if r.count > RUN_MAX {
            run_limit(a, "10000 steps");
            return VecDeque::new();
        }
        match it {
            Item::HookEnd(h) => st(a).run.hooks.retain(|k| *k != h),
            Item::StartEnd => st(a).run.starting = false,
            Item::MacroEnd => {
                let r = &mut st(a).run;
                r.macros = r.macros.saturating_sub(1);
            }
            Item::Key(k) => {
                let r = &mut st(a).run;
                r.played += 1;
                if r.played > PLAYED_MAX {
                    run_limit(a, "4096 keys played");
                    return VecDeque::new();
                }
                r.failed = false;
                play(a, &k);
                if st(a).run.failed {
                    // (a key that failed stops its macro: the rest of its keys dropped)
                    while let Some(Item::Key(_)) = items.front() {
                        items.pop_front();
                    }
                }
            }
            Item::Step(s) => {
                let left = step(a, s);
                if !left.is_empty() {
                    let mut left = left;
                    left.extend(items);
                    return left;
                }
                if st(a).run.queue.is_empty() && st(a).run.count == 0 {
                    // (dropped inside: C-g, a limit)
                    return VecDeque::new();
                }
            }
        }
    }
    items
}

/// One step. What a prompt in it leaves waiting comes back.
fn step(a: &mut App, s: Step) -> VecDeque<Item> {
    let cfg = st(a).config.clone();
    match s {
        Step::Cmd(c, n) => {
            if st(a).run.starting && matches!(c, Cmd::SaveKill | Cmd::Butterfly) {
                echo(a, &cformat!(tr("%s can't run at start"), cmd_name(c)));
                return VecDeque::new();
            }
            for _ in 0..n.max(1) {
                run_cmd(a, c);
                if st(a).mini.open {
                    break;
                }
            }
        }
        Step::User(i) => {
            let Some(c) = cfg.cmds.get(i as usize) else { return VecDeque::new() };
            let r = &mut st(a).run;
            if r.depth >= DEPTH_MAX {
                run_limit(a, "16 levels of commands");
                return VecDeque::new();
            }
            r.depth += 1;
            let items: VecDeque<Item> = c.body.iter().cloned().map(Item::Step).collect();
            let left = exec(a, items);
            st(a).run.depth -= 1;
            return left;
        }
        Step::Call(n) => match cfg.cmd(&n) {
            Some(i) => return step(a, Step::User(i)),
            None => {
                if let Some(c) = crate::grimacskeys::cmd_by_name(&n) {
                    run_cmd(a, c);
                }
            }
        },
        Step::Keys(m) => {
            let Some(keys) = cfg.macros.get(m as usize) else { return VecDeque::new() };
            let r = &mut st(a).run;
            if r.macros >= MACROS_DEEP_MAX {
                run_limit(a, "4 macros deep");
                return VecDeque::new();
            }
            r.macros += 1;
            let mut items: VecDeque<Item> = keys.iter().cloned().map(Item::Key).collect();
            items.push_back(Item::MacroEnd);
            return exec(a, items);
        }
        Step::Insert(xs) => {
            // (at most a literal's limit inserted by one step)
            let mut text = String::new();
            for x in &xs {
                if let Ok(Val::Str(s)) = value(a, x) {
                    if text.len() + s.len() > crate::grimacsread::STRING_MAX {
                        break;
                    }
                    text.push_str(&s);
                }
            }
            insert_text(a, &text);
        }
        Step::FindFile(x) => find_file_step(a, &x),
        Step::Dired(x) => {
            let Ok(Val::Str(p)) = value(a, &x) else { return VecDeque::new() };
            crate::dread::dread_answer(a, crate::dread::DreadAsk::Dir, &p);
        }
        Step::SwitchTo(x) => {
            let Ok(Val::Str(n)) = value(a, &x) else { return VecDeque::new() };
            match g::buf_index(a, &n) {
                Some(i) => cmd::show(a, i),
                // TRANSLATORS: Grimacs's echo area when a command of the init file's switches to a buffer that is not
                // open: %s is its name. One line of about 1000 px at 44 px.
                None => echo(a, &cformat!(tr("No buffer named %s"), n.as_str())),
            }
        }
        Step::Bookmark(x) => {
            let Ok(Val::Str(n)) = value(a, &x) else { return VecDeque::new() };
            cmd::bookmark_jump_named(a, &n);
        }
        Step::Message(f, args) => {
            let Ok(Val::Str(f)) = value(a, &f) else { return VecDeque::new() };
            let vals: Vec<Val> = args.iter().map(|x| value(a, x).unwrap_or(Val::Nil)).collect();
            let text = message_format(&f, &vals);
            echo(a, &text);
        }
        Step::Set(name, v) => {
            let text = format!("(setq {name} {})", v.print(4096));
            let base = st(a).config.clone();
            let (cfg, _) = gi::load_on_top(&base, "*steps*", &text);
            put_quiet(a, cfg);
        }
        // (a buffer's own mode: the current buffer's, not the session's)
        Step::Mode(name, on) if name == "org-indent-mode" => cmd::indent_set(a, on),
        Step::Mode(name, on) => {
            let arg = match on {
                Some(true) => "1",
                Some(false) => "-1",
                None => "'toggle",
            };
            let base = st(a).config.clone();
            let (cfg, _) = gi::load_on_top(&base, "*steps*", &format!("({name} {arg})"));
            put_quiet(a, cfg);
        }
        Step::GotoMin => run_cmd(a, Cmd::BufStart),
        Step::GotoMax => run_cmd(a, Cmd::BufEnd),
    }
    VecDeque::new()
}

/// A built-in command a step runs: what a `[remap]` puts in its place runs instead.
fn run_cmd(a: &mut App, c: Cmd) {
    let cfg = st(a).config.clone();
    match cfg.remaps.iter().find(|(k, _, _)| *k == c).map(|(_, b, _)| b.clone()) {
        Some(Binding::Cmd(k)) if k != c => cmd::run(a, k),
        Some(Binding::User(i)) => {
            let left = step(a, Step::User(i));
            exec_top(a, left);
        }
        Some(Binding::Macro(m)) => {
            let left = step(a, Step::Keys(m));
            exec_top(a, left);
        }
        _ => cmd::run(a, c),
    }
}

/// A config set by a step put in place, its echo kept.
fn put_quiet(a: &mut App, cfg: Config) {
    let e = st(a).echo.clone();
    put(a, cfg);
    st(a).echo = e;
}

/// A step's value worked out now.
fn value(a: &mut App, x: &Sexp) -> Result<Val, gi::Warn> {
    gi::value_now(&st(a).config, x)
}

/// `(find-file PATH)`: on a computer through its reach (a folder in dread, a note as a note); elsewhere a path in
/// Notes (`/notes/inbox.org`, or relative to it).
fn find_file_step(a: &mut App, x: &Sexp) {
    let Ok(Val::Str(p)) = value(a, x) else { return };
    match far() {
        Some(r) => {
            let (_, dir) = cmd::prompt_dir(a, r);
            cmd::visit_path(a, &p, &dir, r, Place::Keep);
        }
        None => {
            let rel = p.strip_prefix("/notes/").or_else(|| p.strip_prefix("~/")).unwrap_or(&p);
            cmd::find_file_answer(a, rel);
        }
    }
}

/// Text put at the caret, as typing puts it.
fn insert_text(a: &mut App, text: &str) {
    if text.is_empty() || !g::may_edit(a) {
        return;
    }
    // (one edit, drawn once: Emacs's insert puts the text at point and leaves the region as it is)
    let at = cur(a).doc.buf.caret();
    if crate::textview::textdoc_replace(&mut cur(a).doc, at, at, text, now_ms()) {
        g::after(a, crate::textview::Did::Edited);
    }
}

/// `(message FORMAT ARGS...)`: `%s` and `%d` (and `%%`) filled from the arguments.
fn message_format(f: &str, vals: &[Val]) -> String {
    let mut out = String::new();
    let mut it = f.chars();
    let mut k = 0;
    while let Some(c) = it.next() {
        // (an echo of at most a literal's limit)
        if out.len() > crate::grimacsread::STRING_MAX {
            break;
        }
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('s') | Some('d') | Some('S') => {
                match vals.get(k) {
                    Some(Val::Str(s)) => out.push_str(s),
                    Some(v) => out.push_str(&v.print()),
                    None => {}
                }
                k += 1;
            }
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

// ---- macros: keys played at the chord layer ----

/// A chord's key code and modifiers found again from its name (the reverse of chord_of): None for a character no
/// key types here, which is typed as text.
pub(crate) fn code_of(ch: &str) -> Option<(i32, u32)> {
    let mut mods = 0u32;
    let mut rest = ch;
    loop {
        let m = match rest.get(..2) {
            Some("C-") => KEYMOD_CTRL,
            Some("M-") => KEYMOD_ALT,
            Some("s-") => KEYMOD_META,
            Some("S-") => KEYMOD_SHIFT,
            _ => break,
        };
        if rest.len() <= 2 {
            break;
        }
        mods |= m as u32;
        rest = &rest[2..];
    }
    let fixed = match rest {
        "ESC" => Some(1),
        "DEL" => Some(14),
        "TAB" => Some(15),
        "<backtab>" => return Some((15, mods | KEYMOD_SHIFT as u32)),
        "RET" => Some(28),
        "SPC" => Some(57),
        "<home>" => Some(102),
        "<up>" => Some(103),
        "<prior>" => Some(104),
        "<left>" => Some(105),
        "<right>" => Some(106),
        "<end>" => Some(107),
        "<down>" => Some(108),
        "<next>" => Some(109),
        "<deletechar>" => Some(111),
        "<insert>" => Some(110),
        _ => None,
    };
    if let Some(c) = fixed {
        return Some((c, mods));
    }
    if let Some(n) = rest.strip_prefix("<f").and_then(|n| n.strip_suffix('>')).and_then(|n| n.parse::<i32>().ok()) {
        return (1..=10).contains(&n).then_some((58 + n, mods));
    }
    let mut cs = rest.chars();
    let (Some(c), None) = (cs.next(), cs.next()) else { return None };
    // (C-S-a: the letter with Shift)
    let want = if mods & KEYMOD_SHIFT as u32 != 0 && c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c };
    let base = mods & !(KEYMOD_SHIFT as u32);
    for code in 1..128 {
        for shift in [0u32, KEYMOD_SHIFT as u32] {
            if keyboard_hw_char(code, shift) == Some(want as u32) {
                return Some((code, base | shift));
            }
        }
    }
    None
}

/// A macro's key played through Grimacs's keys, as a keyboard's key would be.
fn play(a: &mut App, ch: &str) {
    let (code, mods) = code_of(ch).unwrap_or((0, 0));
    g::key_chord(a, Some(ch.to_string()), code, mods, now_ms());
}

// ---- hooks ----

/// A hook's functions as items, with its end; none while it runs already.
fn hook_items(a: &mut App, h: HookId) -> VecDeque<Item> {
    let cfg = st(a).config.clone();
    let runs = cfg.hook(h);
    if runs.is_empty() || st(a).run.hooks.contains(&h) {
        return VecDeque::new();
    }
    st(a).run.hooks.push(h);
    let mut items: VecDeque<Item> = runs
        .iter()
        .map(|r| match r {
            Run::Cmd(c) => Item::Step(Step::Cmd(*c, 1)),
            Run::User(i) => Item::Step(Step::User(*i)),
        })
        .collect();
    items.push_back(Item::HookEnd(h));
    items
}

/// Whether the init file's code is running (a hook's functions, or a command it defined): a mode's command called so
/// turns the mode on, as Lisp's call does in Emacs, rather than toggling it.
pub(crate) fn from_lisp(a: &mut App) -> bool {
    let r = &st(a).run;
    r.depth > 0 || !r.hooks.is_empty()
}

/// A hook run now (a hook already running is not run inside itself).
pub(crate) fn run_hook(a: &mut App, h: HookId) {
    let items = hook_items(a, h);
    if items.is_empty() {
        return;
    }
    if st(a).run.depth == 0 {
        let r = &mut st(a).run;
        r.count = 0;
        r.played = 0;
        r.said = false;
    }
    exec_top(a, items);
}

/// A buffer made for a file or note just visited: its mode's hooks (text-mode-hook before org-mode-hook and
/// markdown-mode-hook, as derived modes run them), then find-file-hook.
pub(crate) fn visited(a: &mut App, i: usize) {
    let mode = g::mode_name(&st(a).bufs[i]);
    let hooks: &[HookId] = match mode {
        "Org" => &[HookId::TextMode, HookId::OrgMode],
        "Markdown" => &[HookId::TextMode, HookId::MarkdownMode],
        "Text" => &[HookId::TextMode],
        "Emacs-Lisp" => &[HookId::ELispMode],
        _ => &[],
    };
    for &h in hooks {
        run_hook(a, h);
    }
    run_hook(a, HookId::FindFile);
}

/// A save the person asked for: before-save-hook before it, after-save-hook after it (never the 2-second write or
/// the auto-save copies).
pub(crate) fn save_hook(a: &mut App, after: bool) {
    run_hook(a, if after { HookId::AfterSave } else { HookId::BeforeSave });
}

/// The mode auto-mode-alist gives a computer file's name (the init file's entries first), and its dialect.
pub(crate) fn mode_of(a: &mut App, name: &str) -> (&'static str, Dialect) {
    match st(a).config.mode_by_name(name) {
        Some("Org") => ("Org", Dialect::Org),
        Some("Markdown") => ("Markdown", Dialect::Md),
        Some(m) => (m, Dialect::Fixed),
        None => crate::gfile::mode_of(name),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const INIT_DOC: &str = include_str!("../../docs/GRIMACS-INIT.md");

    /// docs/GRIMACS-INIT.md's elisp blocks: (the line its fence is on, whether it is marked `skipped`, its text).
    fn doc_blocks() -> Vec<(usize, bool, String)> {
        let mut out = Vec::new();
        let mut open: Option<(usize, bool, String)> = None;
        for (i, line) in INIT_DOC.lines().enumerate() {
            match open.take() {
                None => {
                    if let Some(info) = line.strip_prefix("```elisp") {
                        open = Some((i + 1, info.trim() == "skipped", String::new()));
                    }
                }
                Some((at, skipped, text)) if line.starts_with("```") => out.push((at, skipped, text)),
                Some((at, skipped, mut text)) => {
                    text.push_str(line);
                    text.push('\n');
                    open = Some((at, skipped, text));
                }
            }
        }
        assert!(open.is_none(), "an elisp block is not closed");
        out
    }

    /// Every ```elisp block of docs/GRIMACS-INIT.md loads, on a reader and on a computer, with no errors; a block
    /// marked ```elisp skipped has notes (forms Grimacs does not have), the others none on a computer (a reader notes
    /// the keys it cannot type, `s-`). So the page cannot say what Grimacs does not do. The `keys.el` the page loads
    /// is in each init folder.
    #[test]
    fn every_elisp_block_of_the_init_page_loads() {
        let all = doc_blocks();
        assert!(all.len() >= 8, "{} blocks", all.len());
        let fails = blocks_load("init-doc", &all);
        assert!(fails.is_empty(), "{}", fails.join("\n"));
    }

    /// Init file blocks (the line each starts on, whether it is marked skipped, its text) loaded on a reader and on
    /// a computer, each init folder holding the `keys.el` the init page loads and the home an `org-roam` folder (the
    /// guide's recipe names one): what fails, one line each. A block fails with an error anywhere; unmarked, with a
    /// note on a computer; marked skipped, with no note.
    pub(crate) fn blocks_load(tag: &str, all: &[(usize, bool, String)]) -> Vec<String> {
        let home = crate::gfile::tests::scratch(tag);
        let data = format!("{home}/grimoire");
        for d in [format!("{data}/grimacs"), format!("{data}/notes"), format!("{home}/.grimacs.d"), format!("{home}/org-roam")] {
            std::fs::create_dir_all(d).unwrap();
        }
        for d in [format!("{data}/grimacs"), format!("{home}/.grimacs.d")] {
            std::fs::write(format!("{d}/keys.el"), "(keymap-global-set \"C-c k\" #'kill-line)\n").unwrap();
        }
        assert_eq!(crate::store::store_init(&data), 0);
        let reader = gi::Env { computer: false, system_type: "gnu/linux", dir: gi::InitDir::Data, dir_shown: "/grimacs/".into(), notes_shown: "/notes/".into() };
        let computer = gi::Env { computer: true, system_type: "darwin", dir: gi::InitDir::Home(format!("{home}/.grimacs.d")), dir_shown: "~/.grimacs.d/".into(), notes_shown: "~/grimoire/notes/".into() };
        let mut fails = Vec::new();
        for (at, skipped, text) in all {
            for (env, name) in [(&reader, "reader"), (&computer, "computer")] {
                crate::light::test_files_reach(Some((name == "computer").then(|| crate::gfile::tests::reach_at(&home, false) as &'static dyn FileReach)));
                let c = gi::load(env, Some(text));
                let lines = |all: bool| c.warnings.iter().filter(|w| all || w.error).map(|w| format!("{}:{}: {}", w.file, w.line, w.text)).collect::<Vec<_>>().join("; ");
                if c.errors() > 0 {
                    fails.push(format!("the block at line {at}, on a {name}: {}", lines(false)));
                }
                if !skipped && name == "computer" && !c.warnings.is_empty() {
                    fails.push(format!("the block at line {at}, on a computer, has notes: {}", lines(true)));
                }
                if *skipped && c.warnings.is_empty() {
                    fails.push(format!("the block at line {at} is marked skipped and has no notes"));
                }
            }
        }
        crate::light::test_files_reach(None);
        fails
    }

    /// The init folder on a computer: `~/.grimacs.d` when it is there, and also when neither is; `~/.config/grimacs`
    /// only when `~/.grimacs.d` is not there and it is (Emacs's order). init_path keeps a name inside the folder.
    #[test]
    fn the_init_folder_is_found_as_emacs_finds_its_own() {
        let home = crate::gfile::tests::scratch("init-dir");
        let reach = crate::gfile::tests::reach_at(&home, false);
        let dot = gi::InitDir::Home(format!("{home}/.grimacs.d"));
        assert_eq!(gi::init_dir_of(reach), dot);
        std::fs::create_dir_all(format!("{home}/.config/grimacs")).unwrap();
        assert_eq!(gi::init_dir_of(reach), gi::InitDir::Home(format!("{home}/.config/grimacs")));
        std::fs::create_dir(format!("{home}/.grimacs.d")).unwrap();
        assert_eq!(gi::init_dir_of(reach), dot);
        crate::light::test_files_reach(Some(Some(reach)));
        assert_eq!(gi::init_path(&dot, "init.el"), Some(format!("{home}/.grimacs.d/init.el")));
        for bad in ["", "../x.el", "/etc/hosts", "a\\b.el"] {
            assert_eq!(gi::init_path(&dot, bad), None, "{bad}");
        }
        #[cfg(unix)]
        {
            std::fs::write(format!("{home}/secret.el"), "x").unwrap();
            std::os::unix::fs::symlink(format!("{home}/secret.el"), format!("{home}/.grimacs.d/out.el")).unwrap();
            assert_eq!(gi::init_path(&dot, "out.el"), None);
            assert_eq!(gi::init_read(&dot, "out.el"), Err(gi::ReadFail::NotAllowed));
        }
        std::fs::write(format!("{home}/.grimacs.d/init.el"), "(setq which-key-idle-delay 2)\n").unwrap();
        assert_eq!(gi::init_read(&dot, "init.el").map(|t| t.text), Ok("(setq which-key-idle-delay 2)\n".to_string()));
        assert_eq!(gi::init_read(&dot, "none.el"), Err(gi::ReadFail::Missing));
        std::fs::write(format!("{home}/.grimacs.d/bin.el"), [0xffu8, 0xfe]).unwrap();
        assert_eq!(gi::init_read(&dot, "bin.el"), Err(gi::ReadFail::NotText));
        crate::light::test_files_reach(None);
    }

    /// mac-command-modifier turns Command into Ctrl or Meta (Alt here) where system-type is darwin only; 'super and
    /// other systems keep it as it comes.
    #[test]
    fn command_is_turned_on_darwin_only() {
        let (m, c, al, sh) = (KEYMOD_META as u32, KEYMOD_CTRL as u32, KEYMOD_ALT as u32, KEYMOD_SHIFT as u32);
        assert_eq!(command_mods_on("darwin", gi::CmdMod::Control, m), c);
        assert_eq!(command_mods_on("darwin", gi::CmdMod::Control, m | sh), c | sh);
        assert_eq!(command_mods_on("darwin", gi::CmdMod::Meta, m), al);
        assert_eq!(command_mods_on("darwin", gi::CmdMod::Super, m), m);
        assert_eq!(command_mods_on("darwin", gi::CmdMod::Control, c), c);
        for sys in ["gnu/linux", "windows-nt", ""] {
            assert_eq!(command_mods_on(sys, gi::CmdMod::Control, m), m, "{sys}");
            assert_eq!(command_mods_on(sys, gi::CmdMod::Meta, m), m, "{sys}");
        }
    }

    #[test]
    fn codes_found_again_from_chords() {
        for code in 1..112 {
            for mods in [0u32, KEYMOD_SHIFT as u32, KEYMOD_CTRL as u32, KEYMOD_ALT as u32, KEYMOD_META as u32, (KEYMOD_CTRL | KEYMOD_SHIFT) as u32, (KEYMOD_META | KEYMOD_SHIFT) as u32] {
                let Some(ch) = crate::grimacskeys::chord_of(code, mods) else { continue };
                let (c, m) = code_of(&ch).unwrap_or_else(|| panic!("{ch}"));
                assert_eq!(crate::grimacskeys::chord_of(c, m).as_deref(), Some(ch.as_str()), "{code} {mods}");
            }
        }
        assert_eq!(code_of("é"), None);
    }

    #[test]
    fn messages_fill_their_arguments() {
        assert_eq!(message_format("hi %s, %d%%", &[Val::Str("you".into()), Val::Int(5)]), "hi you, 5%");
        assert_eq!(message_format("%s", &[]), "");
    }

    #[test]
    fn warnings_have_their_headers_and_a_bound() {
        let e = gi::Env { computer: false, system_type: "gnu/linux", dir: gi::InitDir::Data, dir_shown: "/grimacs/".into(), notes_shown: "/notes/".into() };
        let text: String = (0..250).map(|i| format!("(setq x{i} 1)\n")).collect::<String>() + "(setq which-key-idle-delay 20)\n";
        let cfg = gi::load(&e, Some(&text));
        let w = warnings_text(&cfg);
        let lines: Vec<&str> = w.lines().collect();
        assert_eq!(lines[0], "Errors in /grimacs/init.el");
        assert_eq!(lines[1], "init.el:251: which-key-idle-delay is out of range (0 to 10).");
        assert_eq!(lines[3], "Not in Grimacs (skipped)");
        assert_eq!(lines[4], "init.el:1: Not in Grimacs: x0");
        assert_eq!(lines.last().copied(), Some("... (+51)"));
        assert_eq!(lines.len(), 2 + 1 + 1 + 199 + 1);
    }
}
