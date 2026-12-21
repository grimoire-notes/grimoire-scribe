//! Grimacs's minibuffer and its completion list (Rust only, Grimacs, issue #492): a prompt, a line of input and the
//! candidates it finds (docs/GRIMACS.md, section 2).
//!
//! - Input: with a paired keyboard a single line of its own (a TextBuf of at most MINI_INPUT_MAX bytes, the text
//!   note's edit keys) in the echo row, the candidates in up to MINI_ROWS rows above the mode line; on touch the
//!   on-screen keyboard docked at the bottom with the prompt as its title, and a card of up to MINI_TOUCH_ROWS rows
//!   (fewer sideways) above it.
//! - Filtering: Emacs's default completion styles (complstyle.rs, #610): the input as one string (the beginning of
//!   a name, then of a word, then anywhere; accents and case ignored), then several words as partial-completion
//!   finds them (`gar pl` finds "Garden plan"), then, with the caret inside the input and nothing found, what is
//!   before the caret; ties in the caller's order; an empty input (or only spaces) lists every candidate in the
//!   caller's order, so it never finds nothing. A command that creates offers a last row "[Create] <input>" when no
//!   candidate is the input. The candidates' texts are folded once (FoldKeys, made at the first filter or handed
//!   over with the candidates), and an input that only grew at its end (the caret there before and after) searches
//!   only what the input before it found (#606): a typed character costs a pass over the rows still found, never a
//!   fold of every candidate. A caret moved inside the input finds the rows again, as vertico does.
//! - Keys: typing filters at once; C-n, C-p and the arrows move; C-v, M-v and the page keys page; Tab completes the
//!   common prefix; RET takes the selected row (the input when there is none); M-RET takes the input as typed; C-g
//!   and Esc quit. A y-or-n question answers only to y, n and C-g.
//! - A file prompt on a computer (`path`, docs/GRIMACS.md 2.11) is plain Vertico's: the rows are the input's folder's
//!   entries that start with its name part (grimacspath.rs), the prompt line can be selected, RET takes the row's
//!   path (the input as typed on the prompt line), TAB puts the row's path in the input, M-DEL climbs a folder, M-p
//!   and M-n step through file-name-history, a restart (`~/` or `/` after a `/`) shades what is before it; its input
//!   holds PATH_INPUT_MAX bytes.

use crate::prelude::*;
use crate::textedit::TextBuf;
use std::rc::Rc;

/// The input's longest, in bytes.
pub const MINI_INPUT_MAX: usize = 256;
/// A file prompt's input's longest, in bytes.
pub const PATH_INPUT_MAX: usize = 1024;
/// The rows shown with a paired keyboard (vertico's count).
pub const MINI_ROWS: usize = 10;
/// The rows of the touch card, upright and sideways.
pub const MINI_TOUCH_ROWS: usize = 8;
pub const MINI_TOUCH_ROWS_SIDEWAYS: usize = 5;

/// A candidate: its text, a gray note drawn after it (a page's mark, a key), and the caller's own number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cand {
    pub text: String,
    pub note: String,
    pub arg: usize,
}

/// A row drawn otherwise than its candidate's text (org-roam-node-display-template's, #610): the text shown (empty:
/// the candidate's text, when the two are the same), its gray spans (byte ranges of it), and the name a [Create] row
/// is compared with (the node's title or alias).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub shown: String,
    pub gray: Vec<(u32, u32)>,
    pub name: String,
}

/// Candidates' texts folded as i18n_name_match folds them (accents and capitals), in one buffer: what typing is
/// matched against, made once for a list of candidates.
#[derive(Debug, Default)]
pub struct FoldKeys {
    bytes: Vec<u8>,
    /// text i is bytes[at[i]..at[i + 1]]
    at: Vec<u32>,
}

impl FoldKeys {
    /// The texts folded, in their order.
    pub fn of<'a>(texts: impl Iterator<Item = &'a str>) -> FoldKeys {
        let mut k = FoldKeys { bytes: Vec::new(), at: vec![0] };
        for t in texts {
            i18n_fold_into(t.as_bytes(), &mut k.bytes);
            k.at.push(k.bytes.len() as u32);
        }
        k
    }

    /// How many texts it holds.
    pub fn len(&self) -> usize {
        self.at.len().saturating_sub(1)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The first `n` texts' keys (org-roam-refile's rows: node-find's without the pages after them).
    pub fn first(&self, n: usize) -> FoldKeys {
        let n = n.min(self.len());
        FoldKeys { bytes: self.bytes[..self.at[n] as usize].to_vec(), at: self.at[..=n].to_vec() }
    }

    /// Text i, folded.
    pub fn get(&self, i: usize) -> &[u8] {
        &self.bytes[self.at[i] as usize..self.at[i + 1] as usize]
    }
}

/// The minibuffer: its prompt, input and candidates, and the rows found.
#[derive(Default)]
pub struct Mini {
    pub open: bool,
    pub prompt: String,
    pub input: TextBuf,
    pub cands: Vec<Cand>,
    /// the candidates' texts folded (mini_set_cands hands them over; else made at the first filter)
    pub keys: Option<Rc<FoldKeys>>,
    /// the input last filtered, folded (spaces before it left out), the candidates it found in the caller's order,
    /// and where its caret was: an input that only grew at its end searches these
    last: Vec<u8>,
    pool: Vec<usize>,
    last_caret: usize,
    /// the candidates found for the input, best first (indices into cands)
    pub shown: Vec<usize>,
    /// the selected row (the [Create] row is the one after the last shown), and the first row drawn
    pub sel: usize,
    pub top: usize,
    /// the command creates: a [Create] row when no candidate is the input
    pub create: bool,
    pub create_row: bool,
    /// a y-or-n question
    pub yn: bool,
    /// a yes-or-no question (Emacs's yes-or-no-p): RET takes what was typed as it is, never a row it found, so `y`
    /// is not `yes`; with nothing typed, the selected row (a tap picks its row, whatever was typed)
    pub yes_no: bool,
    /// a yes-or-no asked as a y-or-n (the init file's use-short-answers): its y is read as yes, its n as no
    pub short: bool,
    /// one key picks, as Org's read-char asks (org-offer-links-in-entry): RET is every row (Pick of usize::MAX), any
    /// other key typed the answer as itself (Input), C-g quits; a tap picks its row
    pub pick: bool,
    /// opened by touch: the on-screen keyboard holds the input
    pub touch: bool,
    pub kb: Keyboard,
    /// a file prompt on a computer
    pub path: Option<PathMode>,
    /// the first candidates' rows as a display template draws them (None: their texts)
    pub looks: Option<Rc<Vec<Look>>>,
    /// shown after the input, four spaces on (org-read-date's live `=> <2026-12-24 Thu>`)
    pub after: String,
}

/// A file prompt's state on a computer (C-x C-f, C-x d, M-x make-directory).
pub struct PathMode {
    pub reach: &'static dyn crate::gfile::FileReach,
    /// the default folder (absolute) a relative input is joined to
    pub dir: String,
    /// file-name-history, most recent first, as shown (`~/...`)
    pub hist: Vec<String>,
    /// the folder last listed (absolute) and its entries (None: it could not be read)
    pub listed: Option<String>,
    pub listing: Option<Vec<(String, bool)>>,
    /// the prompt line selected, not a row (vertico's allow-prompt)
    pub prompt_sel: bool,
    /// the bytes of the input before a restart (drawn gray, ignored)
    pub shadow: usize,
    /// M-p and M-n's place in hist (None: the input typed), and that input
    pub hist_at: Option<usize>,
    pub hist_saved: String,
}

impl Mini {
    /// The input's longest, in bytes: a file prompt's, or every other's.
    pub fn input_max(&self) -> usize {
        if self.path.is_some() {
            PATH_INPUT_MAX
        } else {
            MINI_INPUT_MAX
        }
    }
}

/// What the minibuffer was left with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MiniEnd {
    /// still open
    None,
    /// a candidate (its arg and text)
    Pick(usize, String),
    /// the [Create] row, or RET with nothing found by a command that creates: the input
    Create(String),
    /// the input as typed (no candidates, or M-RET)
    Input(String),
    Quit,
}

/// What a key did to the minibuffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MiniDid {
    Nothing,
    /// the input changed (the rows found again)
    Edited,
    /// the caret, or the selected row, moved
    Moved,
    End(MiniEnd),
}

/// Opens the minibuffer: `prompt`, `initial` input (the caret at its end), the candidates in the caller's order.
pub fn mini_open(m: &mut Mini, prompt: &str, initial: &str, cands: Vec<Cand>, create: bool, touch: bool) {
    let mut input = TextBuf::new(&initial[..floor_char_boundary(initial, MINI_INPUT_MAX)]);
    let n = input.len();
    input.set_caret(n, false);
    *m = Mini { open: true, prompt: prompt.to_string(), input, cands, create, touch, ..Default::default() };
    if touch {
        let mut title = String::from(prompt.trim_end());
        if let Some(t) = title.strip_suffix(':') {
            title = t.to_string();
        }
        keyboard_open(&mut m.kb, &title, m.input.text().as_bytes());
    }
    mini_filter(m);
}

/// Opens a file prompt on a computer: `initial` (a folder, `~/...`), relative input joined to `dir`, the rows found
/// in the input's folder (docs/GRIMACS.md 2.11).
#[allow(clippy::too_many_arguments)]
pub fn mini_open_path(m: &mut Mini, prompt: &str, initial: &str, dir: &str, reach: &'static dyn crate::gfile::FileReach, hist: Vec<String>, touch: bool) {
    mini_open(m, prompt, "", Vec::new(), false, touch);
    m.path = Some(PathMode { reach, dir: dir.to_string(), hist, listed: None, listing: None, prompt_sel: false, shadow: 0, hist_at: None, hist_saved: String::new() });
    m.input = TextBuf::new("");
    let t = initial[..floor_char_boundary(initial, PATH_INPUT_MAX)].to_string();
    set_text(m, &t);
    if m.touch {
        keyboard_close(&mut m.kb);
        let mut title = String::from(prompt.trim_end());
        if let Some(t) = title.strip_suffix(':') {
            title = t.to_string();
        }
        keyboard_open(&mut m.kb, &title, m.input.text().as_bytes());
    }
}

/// The input made `t` (the caret at its end) and the rows found again.
fn set_text(m: &mut Mini, t: &str) {
    m.input = TextBuf::new(t);
    let n = m.input.len();
    m.input.set_caret(n, false);
    mini_filter(m);
}

/// A file prompt's rows found again: the input's folder listed (once while it stays the same), its entries that
/// start with the name part, in grimacspath's order; the prompt line selected as vertico-preselect 'directory has it.
fn path_filter(m: &mut Mini) {
    use crate::grimacspath as gp;
    let Some(p) = m.path.as_mut() else { return };
    let input = m.input.text().to_string();
    let (shadow, folder, name) = gp::parse_input(&input, p.reach);
    p.shadow = shadow;
    let abs = if folder.is_empty() { Some(p.dir.clone()) } else { crate::gfile::expand(folder, &p.dir, p.reach).ok() };
    if p.listed != abs || p.listing.is_none() {
        p.listing = abs.as_deref().and_then(crate::gfile::list_dir);
        p.listed = abs.clone();
    }
    let fold = p.reach.fold_case();
    let hist_abs: Vec<String> = p.hist.iter().filter_map(|h| crate::gfile::expand(h, &p.dir, p.reach).ok()).collect();
    let hist = abs.as_deref().map(|f| gp::hist_names(&hist_abs, f, fold)).unwrap_or_default();
    let rows = p.listing.as_deref().map(|l| gp::rows(l, name, fold, &hist)).unwrap_or_default();
    p.prompt_sel = gp::preselect_prompt(rows.is_empty(), name.is_empty(), p.listing.is_some());
    m.cands = rows.into_iter().enumerate().map(|(i, t)| Cand { text: t, note: String::new(), arg: i }).collect();
    m.shown = (0..m.cands.len()).collect();
    m.create_row = false;
    m.sel = 0;
    m.top = 0;
}

/// A file prompt's row `i` as a path: the input's folder part (after any restart) and the row.
pub fn path_of_row(m: &Mini, i: usize) -> Option<String> {
    let p = m.path.as_ref()?;
    let row = &m.cands[*m.shown.get(i)?].text;
    let (_, folder, _) = crate::grimacspath::parse_input(m.input.text(), p.reach);
    Some(format!("{folder}{row}"))
}

/// TAB in a file prompt: the selected row's path (the first row's with the prompt line selected) in the input.
fn path_insert(m: &mut Mini) -> bool {
    let prompt = m.path.as_ref().is_some_and(|p| p.prompt_sel);
    let i = if prompt { 0 } else { m.sel };
    let Some(t) = path_of_row(m, i) else { return false };
    set_text(m, &t);
    true
}

/// M-p (`back`) and M-n in a file prompt: file-name-history's entries in the input, the typed input again after
/// the newest.
fn path_history(m: &mut Mini, back: bool) -> bool {
    let Some(p) = m.path.as_mut() else { return false };
    let at = match (p.hist_at, back) {
        (None, true) if !p.hist.is_empty() => Some(0),
        (Some(k), true) if k + 1 < p.hist.len() => Some(k + 1),
        (Some(0), false) => None,
        (Some(k), false) => Some(k - 1),
        _ => return false,
    };
    if p.hist_at.is_none() {
        p.hist_saved = m.input.text().to_string();
    }
    p.hist_at = at;
    let t = match at {
        Some(k) => p.hist[k].clone(),
        None => p.hist_saved.clone(),
    };
    set_text(m, &t);
    if let Some(p) = m.path.as_mut() {
        p.hist_at = at;
    }
    true
}

/// A file prompt's own keys (None: the minibuffer's keys go on).
fn path_key(m: &mut Mini, chord: &str, rows: usize) -> Option<MiniDid> {
    let prompt = m.path.as_ref()?.prompt_sel;
    let n = mini_rows(m);
    Some(match chord {
        "RET" => MiniDid::End(mini_ret(m)),
        "M-RET" => MiniDid::End(MiniEnd::Input(m.input.text().to_string())),
        "TAB" => {
            if path_insert(m) {
                MiniDid::Edited
            } else {
                MiniDid::Nothing
            }
        }
        "C-p" | "<up>" if !prompt && m.sel == 0 && n > 0 => {
            m.path.as_mut()?.prompt_sel = true;
            MiniDid::Moved
        }
        "C-p" | "<up>" if prompt => MiniDid::Nothing,
        "C-n" | "<down>" if prompt => {
            if n == 0 {
                return Some(MiniDid::Nothing);
            }
            m.path.as_mut()?.prompt_sel = false;
            m.sel = 0;
            mini_scroll(m, rows);
            MiniDid::Moved
        }
        "C-v" | "<next>" if prompt && n > 0 => {
            m.path.as_mut()?.prompt_sel = false;
            mini_move(m, rows as i32, rows);
            MiniDid::Moved
        }
        "M-DEL" => {
            let t = crate::grimacspath::climb(m.input.text()).to_string();
            if t == m.input.text() {
                return Some(MiniDid::Nothing);
            }
            set_text(m, &t);
            MiniDid::Edited
        }
        "M-p" | "M-n" => {
            if path_history(m, chord == "M-p") {
                MiniDid::Edited
            } else {
                MiniDid::Nothing
            }
        }
        _ => return None,
    })
}

/// A y-or-n question as a minibuffer: its two rows `y` and `n`.
pub fn mini_open_yn(m: &mut Mini, prompt: &str, touch: bool) {
    let cands = vec![Cand { text: "y".into(), note: String::new(), arg: 1 }, Cand { text: "n".into(), note: String::new(), arg: 0 }];
    mini_open(m, prompt, "", cands, false, touch);
    m.yn = true;
}

/// The largest char boundary of `s` at or below `max`.
fn floor_char_boundary(s: &str, max: usize) -> usize {
    let mut i = max.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// The rows there are: those found, and the [Create] row.
pub fn mini_rows(m: &Mini) -> usize {
    m.shown.len() + m.create_row as usize
}

/// The candidates found again for the input: ranked by Emacs's completion styles (complstyle.rs), ties in the
/// caller's order; an empty input lists them all. The selection goes to the first row.
pub fn mini_filter(m: &mut Mini) {
    if m.path.is_some() {
        path_filter(m);
        return;
    }
    let q = m.input.text().trim();
    m.shown.clear();
    m.last_caret = m.input.caret();
    if q.is_empty() {
        m.shown.extend(0..m.cands.len());
        m.last.clear();
        m.pool.clear();
    } else {
        if m.keys.as_ref().is_none_or(|k| k.len() != m.cands.len()) {
            m.keys = Some(Rc::new(FoldKeys::of(m.cands.iter().map(|c| c.text.as_str()))));
            m.last.clear();
            m.pool.clear();
        }
        let keys = m.keys.clone().unwrap_or_default();
        let t = m.input.text();
        let caret = m.input.caret().min(t.len());
        let at_end = t[caret..].trim().is_empty();
        let mut fq = Vec::with_capacity(t.len() + 4);
        i18n_fold_into(t[..caret].trim_start().as_bytes(), &mut fq);
        let mut after = Vec::new();
        if !at_end {
            i18n_fold_into(t[caret..].as_bytes(), &mut after);
        }
        let sq = crate::complstyle::style_query(&fq, &after);
        // (an input that only grew at its end finds nothing the one before it did not: only those are searched)
        let narrow = at_end && !m.last.is_empty() && fq.starts_with(&m.last);
        let pool = std::mem::take(&mut m.pool);
        let mut found = Vec::with_capacity(if narrow { pool.len() } else { 64 });
        // (best first, ties in the caller's order: basic's three classes, then partial-completion's three)
        let mut by: [Vec<usize>; 6] = Default::default();
        let mut take = |i: usize| {
            let c = crate::complstyle::style_class(keys.get(i), &sq);
            if c > 0 {
                found.push(i);
                if c == 6 {
                    m.shown.push(i);
                } else {
                    by[c as usize].push(i);
                }
            }
        };
        if narrow {
            pool.iter().for_each(|&i| take(i));
        } else {
            (0..keys.len()).for_each(&mut take);
        }
        for c in (1..6).rev() {
            m.shown.append(&mut by[c]);
        }
        if m.shown.is_empty() && !at_end {
            // (emacs22: what is before the caret, as one string)
            let mut by: [Vec<usize>; 4] = Default::default();
            for i in 0..keys.len() {
                if let Some(c @ 1..) = sq.emacs22_class(keys.get(i)) {
                    by[c as usize].push(i);
                }
            }
            for c in (1..4).rev() {
                m.shown.append(&mut by[c]);
            }
        }
        m.pool = found;
        // (a caret inside the input: the next input is found afresh)
        m.last = if at_end { fq } else { Vec::new() };
    }
    m.create_row = m.create && !q.is_empty() && !(0..m.cands.len()).any(|i| mini_name(m, i) == q);
    m.sel = 0;
    m.top = 0;
}

/// Candidate i's name: its look's (a display template's row), or its text.
fn mini_name(m: &Mini, i: usize) -> &str {
    match m.looks.as_ref().and_then(|l| l.get(i)) {
        Some(l) => &l.name,
        None => &m.cands[i].text,
    }
}

/// A look's text: its own, or its candidate's `cand` when it has none.
fn look_text<'a>(l: &'a Look, cand: &'a str) -> &'a str {
    if l.shown.is_empty() {
        cand
    } else {
        &l.shown
    }
}

/// Candidate i's look, when a display template draws it.
fn mini_look(m: &Mini, i: usize) -> Option<&Look> {
    m.looks.as_ref().and_then(|l| l.get(i))
}

/// The first candidates' looks put in place (the rows drawn again by the caller).
pub fn mini_set_looks(m: &mut Mini, looks: Option<Rc<Vec<Look>>>) {
    m.looks = looks;
    let q = m.input.text().trim();
    m.create_row = m.create && !q.is_empty() && !(0..m.cands.len()).any(|i| mini_name(m, i) == q);
}

/// After a caret move: the rows found again when what the caret splits the input into matters (it is, or was,
/// inside the input). True when they were.
fn mini_refilter_caret(m: &mut Mini) -> bool {
    if m.path.is_some() || m.input.caret() == m.last_caret {
        return false;
    }
    let t = m.input.text();
    let inside = |c: usize| !t[c.min(t.len())..].trim().is_empty();
    if !inside(m.input.caret()) && !inside(m.last_caret) {
        m.last_caret = m.input.caret();
        return false;
    }
    mini_filter(m);
    true
}

/// The candidates put in place (with their folded texts when the caller keeps them), the rows found again.
pub fn mini_set_cands(m: &mut Mini, cands: Vec<Cand>, keys: Option<Rc<FoldKeys>>) {
    m.cands = cands;
    m.keys = keys;
    m.looks = None;
    m.last.clear();
    m.pool.clear();
    mini_filter(m);
}

/// The input set to `text` (the on-screen keyboard's line), the rows found again.
pub fn mini_set_input(m: &mut Mini, text: &str) {
    let t = &text[..floor_char_boundary(text, m.input_max())];
    if t == m.input.text() {
        return;
    }
    m.input = TextBuf::new(t);
    let n = m.input.len();
    m.input.set_caret(n, false);
    mini_filter(m);
}

/// The selection moved by `delta` rows (stopping at the ends), the first row drawn kept so it shows among `rows`.
pub fn mini_move(m: &mut Mini, delta: i32, rows: usize) -> bool {
    let n = mini_rows(m);
    if n == 0 {
        return false;
    }
    let to = (m.sel as i64 + delta as i64).clamp(0, n as i64 - 1) as usize;
    let moved = to != m.sel;
    m.sel = to;
    mini_scroll(m, rows);
    moved
}

/// The first row drawn moved so the selection is among `rows`.
pub fn mini_scroll(m: &mut Mini, rows: usize) {
    let rows = rows.max(1);
    if m.sel < m.top {
        m.top = m.sel;
    } else if m.sel >= m.top + rows {
        m.top = m.sel + 1 - rows;
    }
}

/// Tab: the input completed to what every candidate whose text starts with it (case ignored) has in common, or,
/// when none does, what every row found has in common. False when nothing was added.
pub fn mini_complete(m: &mut Mini) -> bool {
    let q = m.input.text().to_string();
    let lower = q.to_lowercase();
    let mut pool: Vec<&str> = m.shown.iter().map(|&i| m.cands[i].text.as_str()).filter(|t| t.to_lowercase().starts_with(&lower)).collect();
    if pool.is_empty() {
        return false;
    }
    pool.dedup();
    let mut common = pool[0].to_string();
    for t in &pool[1..] {
        let n = common.chars().zip(t.chars()).take_while(|(a, b)| a.to_lowercase().eq(b.to_lowercase())).map(|(a, _)| a.len_utf8()).sum();
        common.truncate(n);
    }
    if common.len() <= q.len() {
        return false;
    }
    mini_set_input(m, &common);
    true
}

/// RET: the selected row, or the [Create] row, or (nothing found) the input: as Create for a command that creates.
/// A yes-or-no question with something typed: the input, as typed.
pub fn mini_ret(m: &Mini) -> MiniEnd {
    if m.pick {
        return MiniEnd::Pick(usize::MAX, String::new());
    }
    if let Some(p) = &m.path {
        // (a row: its path; the prompt line, or no row: the input as typed)
        return match (p.prompt_sel, path_of_row(m, m.sel)) {
            (false, Some(t)) => MiniEnd::Input(t),
            _ => MiniEnd::Input(m.input.text().to_string()),
        };
    }
    let input = m.input.text().trim().to_string();
    if m.yes_no && !input.is_empty() {
        return MiniEnd::Input(input);
    }
    if m.sel < m.shown.len() {
        let c = &m.cands[m.shown[m.sel]];
        return MiniEnd::Pick(c.arg, c.text.clone());
    }
    if m.create && !input.is_empty() {
        return MiniEnd::Create(input);
    }
    MiniEnd::Input(m.input.text().to_string())
}

/// `n/N`: the selected row's number from 1 and how many rows there are (`0/0` for none).
pub fn mini_count(m: &Mini) -> String {
    let n = mini_rows(m);
    if m.path.as_ref().is_some_and(|p| p.prompt_sel) {
        // (vertico's count with the prompt line selected)
        return format!("*/{n}");
    }
    format!("{}/{}", if n == 0 { 0 } else { m.sel + 1 }, n)
}

/// Row `i`'s text as drawn: a candidate's, or "[Create] <input>".
pub fn mini_row_text(m: &Mini, i: usize) -> Option<String> {
    if i < m.shown.len() {
        if let Some(l) = mini_look(m, m.shown[i]) {
            return Some(look_text(l, &m.cands[m.shown[i]].text).to_string());
        }
        return Some(m.cands[m.shown[i]].text.clone());
    }
    // TRANSLATORS: Grimacs's minibuffer, the last row when what was typed names nothing yet: a tap (or Enter) makes
    // it (%s is what was typed). One row of about 1500 px at 44 px.
    (i == m.shown.len() && m.create_row).then(|| cformat!(tr("[Create] %s"), m.input.text().trim()))
}

/// A paired keyboard's key on the minibuffer (its chord as Emacs names it, and the key itself for typing).
pub fn mini_key(m: &mut Mini, chord: Option<&str>, code: i32, mods: u32, rows: usize) -> MiniDid {
    let did = |b: bool| if b { MiniDid::Moved } else { MiniDid::Nothing };
    if m.pick {
        return match chord {
            Some("C-g") | Some("ESC") => MiniDid::End(MiniEnd::Quit),
            Some("RET") => MiniDid::End(mini_ret(m)),
            Some(c) => MiniDid::End(MiniEnd::Input(c.to_string())),
            None => MiniDid::Nothing,
        };
    }
    if m.yn {
        return match chord {
            Some("y") | Some("Y") => MiniDid::End(MiniEnd::Pick(1, "y".into())),
            Some("n") | Some("N") => MiniDid::End(MiniEnd::Pick(0, "n".into())),
            Some("C-g") | Some("ESC") => MiniDid::End(MiniEnd::Quit),
            _ => MiniDid::Nothing,
        };
    }
    if m.path.is_some() {
        if let Some(did) = path_key(m, chord.unwrap_or(""), rows) {
            return did;
        }
    }
    match chord.unwrap_or("") {
        "C-g" | "ESC" => return MiniDid::End(MiniEnd::Quit),
        "RET" => return MiniDid::End(mini_ret(m)),
        "M-RET" => return MiniDid::End(MiniEnd::Input(m.input.text().to_string())),
        "TAB" => return if mini_complete(m) { MiniDid::Edited } else { MiniDid::Nothing },
        "C-n" | "<down>" => return did(mini_move(m, 1, rows)),
        "C-p" | "<up>" => return did(mini_move(m, -1, rows)),
        "C-v" | "<next>" => return did(mini_move(m, rows as i32, rows)),
        "M-v" | "<prior>" => return did(mini_move(m, -(rows as i32), rows)),
        _ => {}
    }
    let max = m.input_max();
    let b = &mut m.input;
    let moved = match chord.unwrap_or("") {
        "C-f" | "<right>" => Some(b.move_char(false, false, false)),
        "C-b" | "<left>" => Some(b.move_char(true, false, false)),
        "M-f" => Some(b.move_char(false, true, false)),
        "M-b" => Some(b.move_char(true, true, false)),
        "C-a" | "<home>" => Some(b.move_doc(false, false)),
        "C-e" | "<end>" => Some(b.move_doc(true, false)),
        _ => None,
    };
    if let Some(moved) = moved {
        // (the styles read the caret: basic's and partial-completion's `point`, emacs22)
        mini_refilter_caret(m);
        return did(moved);
    }
    let b = &mut m.input;
    let changed = match chord.unwrap_or("") {
        "DEL" => b.backspace(),
        "C-d" | "<deletechar>" => b.delete_forward(),
        "M-DEL" => b.delete_word(false),
        "M-d" => b.delete_word(true),
        "C-k" => {
            let n = b.len();
            b.set_caret(n, true);
            b.replace_selection("")
        }
        "C-y" => insert(b, &keyboard_clipboard(), max),
        _ => match keyboard_hw_char(code, mods) {
            Some(ch) => char::from_u32(ch).is_some_and(|c| insert(b, c.encode_utf8(&mut [0u8; 4]), max)),
            None => return MiniDid::Nothing,
        },
    };
    if changed {
        mini_filter(m);
        MiniDid::Edited
    } else {
        MiniDid::Nothing
    }
}

/// `s` (its first line) typed at the input's caret while it fits `max` bytes.
fn insert(b: &mut TextBuf, s: &str, max: usize) -> bool {
    let line = s.split('\n').next().unwrap_or("");
    let room = max.saturating_sub(b.len() - (b.selection().1 - b.selection().0));
    b.replace_selection(&line[..floor_char_boundary(line, room)])
}

// ---- drawing ----

/// Where the minibuffer's line puts its input in `r`: the input's left end (left of the prompt's end when a long
/// input is scrolled so that its caret stays on the line, as Emacs's minibuffer keeps point in sight) and the
/// caret's x.
pub fn mini_line_layout(r: Rect, m: &Mini) -> (i32, i32, i32) {
    let px = ui_text_size();
    let x = r.x + font_measure(FontFace::FixedBold, px, &m.prompt);
    let t = m.input.text();
    let caret = font_measure(FontFace::Fixed, px, &t[..m.input.caret()]);
    let room = (r.x + r.w - ui_px(24.0) - x).max(0);
    let left = x - (caret - room).max(0);
    (x, left, left + caret)
}

/// The minibuffer's line (a paired keyboard's): the prompt in bold, then the input with its caret, in the fixed
/// face, into `r` (cleared first). A long input is scrolled left past the prompt's end (mini_line_layout).
pub fn mini_draw_line(c: &mut Canvas, r: Rect, m: &Mini) {
    canvas_fill(c, r, 255);
    let px = ui_text_size();
    let (asc, desc) = (font_ascent(FontFace::Fixed, px), font_descent(FontFace::Fixed, px));
    let base = r.y + (r.h - asc - desc) / 2 + asc;
    canvas_set_clip(c, r);
    font_draw(c, FontFace::FixedBold, px, r.x, base, &m.prompt, 0);
    let (x, left, cx) = mini_line_layout(r, m);
    canvas_set_clip(c, Rect::new(x, r.y, (r.x + r.w - x).max(0), r.h));
    let t = m.input.text();
    // (a file prompt's text before a restart in the marker gray: file-name-shadow-mode)
    let shadow = m.path.as_ref().map_or(0, |p| p.shadow.min(t.len()));
    let x2 = left + font_draw(c, FontFace::Fixed, px, left, base, &t[..shadow], 0x80);
    let x3 = x2 + font_draw(c, FontFace::Fixed, px, x2, base, &t[shadow..], 0);
    if !m.after.is_empty() {
        font_draw(c, FontFace::Fixed, px, x3 + font_measure(FontFace::Fixed, px, "    "), base, &m.after, 0);
    }
    canvas_fill(c, Rect::new(cx, base - asc, ui_px(4.0).max(2), asc + desc), 0);
    canvas_reset_clip(c);
    if m.path.as_ref().is_some_and(|p| p.prompt_sel) && !m.shown.is_empty() {
        // (the prompt line selected, as vertico draws it in its current row's face)
        canvas_invert(c, r);
    }
}

/// The rows of candidates from the first drawn, at most `max`, each `row_h` tall, into `r` (cleared first, a rule
/// along its top): the selected row inverse, a note in gray at the row's right, the first row after the count.
/// Returns the rects of the rows drawn (row i's number is `m.top + i`).
pub fn mini_draw_rows(c: &mut Canvas, r: Rect, m: &Mini, max: usize, row_h: i32) -> Vec<Rect> {
    canvas_fill(c, r, 255);
    canvas_fill(c, Rect::new(r.x, r.y, r.w, ui_px(3.0).max(2)), 0);
    let px = ui_text_size();
    let pad = ui_px(16.0);
    let mut rects = Vec::new();
    let n = mini_rows(m);
    for k in 0..max.min(n.saturating_sub(m.top)) {
        let i = m.top + k;
        let row = Rect::new(r.x, r.y + ui_px(8.0) + k as i32 * row_h, r.w, row_h);
        let text = mini_row_text(m, i).unwrap_or_default();
        let lead = if k == 0 { format!("{} ", mini_count(m)) } else { String::new() };
        let lw = if lead.is_empty() { 0 } else { font_measure(FontFace::Fixed, px, &lead) };
        if !lead.is_empty() {
            font_draw_left_name(c, FontFace::Fixed, px, Rect::new(row.x + pad, row.y, lw, row.h), &lead, 0x50);
        }
        let note = (i < m.shown.len()).then(|| m.cands[m.shown[i]].note.as_str()).unwrap_or("");
        let nw = if note.is_empty() { 0 } else { font_measure(FontFace::Fixed, px, note) + pad };
        let tr_ = Rect::new(row.x + pad + lw, row.y, (row.w - 2 * pad - lw - nw).max(0), row.h);
        match (i < m.shown.len()).then(|| mini_look(m, m.shown[i])).flatten() {
            Some(l) => draw_look(c, tr_, px, l, &m.cands[m.shown[i]].text),
            None => font_draw_left_name(c, FontFace::Fixed, px, tr_, &text, 0),
        }
        if !note.is_empty() {
            font_draw_left_name(c, FontFace::Fixed, px, Rect::new(row.x + row.w - pad - nw + pad, row.y, nw - pad, row.h), note, 0x70);
        }
        if i == m.sel && !m.path.as_ref().is_some_and(|p| p.prompt_sel) {
            canvas_invert(c, row);
        }
        rects.push(row);
    }
    rects
}

/// A display template's row in `r`: its text, the gray spans in the note's gray (org-tag's face, a propertize'd
/// part), cut at the row's end.
fn draw_look(c: &mut Canvas, r: Rect, px: f32, l: &Look, cand: &str) {
    let (asc, desc) = (font_ascent(FontFace::Fixed, px), font_descent(FontFace::Fixed, px));
    let base = r.y + (r.h - (asc + desc)) / 2 + asc;
    canvas_set_clip(c, r);
    let (mut x, mut at) = (r.x, 0usize);
    let t = look_text(l, cand);
    for &(a, b) in &l.gray {
        let (a, b) = ((a as usize).clamp(at, t.len()), (b as usize).clamp(at, t.len()));
        if !t.is_char_boundary(a) || !t.is_char_boundary(b) {
            continue;
        }
        x += font_draw(c, FontFace::Fixed, px, x, base, &t[at..a], 0);
        x += font_draw(c, FontFace::Fixed, px, x, base, &t[a..b], 0x70);
        at = b;
    }
    font_draw(c, FontFace::Fixed, px, x, base, &t[at..], 0);
    canvas_reset_clip(c);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cands(names: &[&str]) -> Vec<Cand> {
        names.iter().enumerate().map(|(i, n)| Cand { text: n.to_string(), note: String::new(), arg: i }).collect()
    }

    fn typed(m: &mut Mini, s: &str) {
        let max = m.input_max();
        for ch in s.chars() {
            insert(&mut m.input, ch.encode_utf8(&mut [0u8; 4]), max);
        }
        mini_filter(m);
    }

    fn rows(m: &Mini) -> Vec<String> {
        (0..mini_rows(m)).filter_map(|i| mini_row_text(m, i)).collect()
    }

    /// The file prompt on a computer (docs/GRIMACS.md 2.11): its rows are the input's folder's; RET, M-RET and TAB on
    /// a file row, a folder row and the prompt line; C-p up to the prompt line; M-DEL climbing; a restart's shadow;
    /// the 1024-byte input.
    #[test]
    fn the_file_prompt_keys() {
        let home = crate::gfile::tests::scratch("minipath");
        std::fs::create_dir(format!("{home}/Documents")).unwrap();
        std::fs::write(format!("{home}/Documents/plan.txt"), "").unwrap();
        std::fs::write(format!("{home}/Documents/planner.org"), "").unwrap();
        std::fs::write(format!("{home}/notes.txt"), "").unwrap();
        let r = crate::gfile::tests::reach_at(&home, false);
        let mut m = Mini::default();
        let key = |m: &mut Mini, chord: &str| mini_key(m, Some(chord), 0, 0, 10);
        let prompt = |m: &Mini| m.path.as_ref().unwrap().prompt_sel;
        mini_open_path(&mut m, "Find file: ", "~/", &home, r, Vec::new(), false);
        assert_eq!((m.input.text(), prompt(&m), mini_count(&m)), ("~/", true, "*/2".to_string()), "a folder, no name: the prompt line");
        assert_eq!(rows(&m), ["notes.txt", "Documents/"]);
        assert_eq!(key(&mut m, "RET"), MiniDid::End(MiniEnd::Input("~/".into())), "the prompt: the input as typed");
        typed(&mut m, "Doc");
        assert_eq!((rows(&m), prompt(&m)), (vec!["Documents/".to_string()], false));
        assert_eq!(key(&mut m, "RET"), MiniDid::End(MiniEnd::Input("~/Documents/".into())), "a folder row: its path");
        assert_eq!(key(&mut m, "TAB"), MiniDid::Edited);
        assert_eq!((m.input.text(), prompt(&m)), ("~/Documents/", true), "TAB went in: the prompt line again");
        assert_eq!(rows(&m), ["plan.txt", "planner.org"]);
        assert_eq!(key(&mut m, "C-n"), MiniDid::Moved);
        assert!(!prompt(&m) && m.sel == 0);
        assert_eq!(key(&mut m, "C-p"), MiniDid::Moved);
        assert!(prompt(&m), "C-p from the first row: the prompt line");
        assert_eq!(key(&mut m, "TAB"), MiniDid::Edited);
        assert_eq!(m.input.text(), "~/Documents/plan.txt", "TAB on the prompt line: the first row");
        mini_set_input(&mut m, "~/Documents/plan");
        assert_eq!(key(&mut m, "RET"), MiniDid::End(MiniEnd::Input("~/Documents/plan.txt".into())), "a file row: its path");
        assert_eq!(key(&mut m, "M-RET"), MiniDid::End(MiniEnd::Input("~/Documents/plan".into())), "M-RET: as typed");
        mini_set_input(&mut m, "~/Documents/plan.md");
        assert!(rows(&m).is_empty() && prompt(&m));
        assert_eq!(key(&mut m, "RET"), MiniDid::End(MiniEnd::Input("~/Documents/plan.md".into())), "no row: a new file");
        assert_eq!(key(&mut m, "M-DEL"), MiniDid::Edited);
        assert_eq!(m.input.text(), "~/Documents/");
        assert_eq!(key(&mut m, "M-DEL"), MiniDid::Edited);
        assert_eq!(m.input.text(), "~/");
        mini_set_input(&mut m, "~/Documents//etc/");
        assert_eq!(m.path.as_ref().unwrap().shadow, 12, "the restart: what is before it is the shadow");
        mini_set_input(&mut m, &"a".repeat(2000));
        assert_eq!(m.input.text().len(), PATH_INPUT_MAX);
        let mut plain = Mini::default();
        mini_open(&mut plain, "M-x ", "", Vec::new(), false, false);
        mini_set_input(&mut plain, &"a".repeat(2000));
        assert_eq!(plain.input.text().len(), MINI_INPUT_MAX, "every other prompt keeps its length");
        let _ = std::fs::remove_dir_all(&home);
    }

    // An empty input (or only spaces) lists every candidate in the caller's order; it never finds nothing.
    #[test]
    fn an_empty_input_lists_every_candidate() {
        let mut m = Mini::default();
        mini_open(&mut m, "Node: ", "", cands(&["Waves", "Oscillations", "Physics"]), true, false);
        assert_eq!(rows(&m), ["Waves", "Oscillations", "Physics"]);
        assert_eq!(mini_count(&m), "1/3");
        typed(&mut m, "  ");
        assert_eq!(rows(&m), ["Waves", "Oscillations", "Physics"]);
        assert!(!m.create_row);
    }

    // Filtering ranks the beginning of a name, then of a word, then anywhere; ties keep the caller's order; accents
    // and case are ignored.
    #[test]
    fn filtering_ranks_and_keeps_ties_in_order() {
        let mut m = Mini::default();
        let names = ["Standing waves", "Waves", "Microwaves", "Wavelets", "Café notes", "Sea"];
        mini_open(&mut m, "Node: ", "", cands(&names), false, false);
        typed(&mut m, "wave");
        assert_eq!(rows(&m), ["Waves", "Wavelets", "Standing waves", "Microwaves"]);
        mini_set_input(&mut m, "CAFE");
        assert_eq!(rows(&m), ["Café notes"]);
        mini_set_input(&mut m, "zzz");
        assert!(rows(&m).is_empty());
        assert_eq!(mini_count(&m), "0/0");
        assert_eq!(mini_ret(&m), MiniEnd::Input("zzz".into()));
    }

    // Several words find as partial-completion does, after the rows that hold the input as one string (#610):
    // `gar pl` finds "Garden plan"; one word ranks as it did.
    #[test]
    fn several_words_find_as_partial_completion() {
        let mut m = Mini::default();
        let names = ["Cigars planes", "Garden plan", "My garden plan", "Gar pl notes", "Garden", "Garden-plan", "Plan garden"];
        mini_open(&mut m, "Node: ", "", cands(&names), false, false);
        typed(&mut m, "gar pl");
        assert_eq!(rows(&m), ["Gar pl notes", "Garden plan", "My garden plan", "Cigars planes"]);
        mini_set_input(&mut m, "gar-pl");
        assert_eq!(rows(&m), ["Garden-plan"]);
        mini_set_input(&mut m, "garden");
        assert_eq!(rows(&m), ["Garden plan", "Garden", "Garden-plan", "My garden plan", "Plan garden"]);
        // M-x's o-r-n-f
        let mut x = Mini::default();
        mini_open(&mut x, "M-x ", "", cands(&["org-roam-node-insert", "org-roam-node-find", "find-file"]), false, false);
        typed(&mut x, "o-r-n-f");
        assert_eq!(rows(&x), ["org-roam-node-find"]);
    }

    // An input that only grew at its end searches only the rows found before (#606), for every kind of growth: a
    // letter, a space, a letter after a space, a delimiter and `*`; each step finds what a fresh search finds.
    #[test]
    fn a_grown_input_searches_the_rows_found_before() {
        let names = [
            "Garden plan", "Garden", "My garden plan", "Cigar planet", "Garden-plan", "Garden  plan", "Gar p", "Gardens of plenty",
            "Xgarden plan", "Plan garden", "Cigar, garden plan", "Café plans", "gar", "Gare du Nord", "Ga*", "Org-roam",
        ];
        for input in ["gar plan", "gar  pl", "ga-p", "g*n p", "café pl", "o-r"] {
            let mut m = Mini::default();
            mini_open(&mut m, "Node: ", "", cands(&names), false, false);
            let mut typed_so_far = String::new();
            for ch in input.chars() {
                let before = m.last.clone();
                typed(&mut m, ch.encode_utf8(&mut [0u8; 4]));
                typed_so_far.push(ch);
                // (narrowed: the input before was kept, and this one grew from it)
                if !before.is_empty() {
                    assert!(m.last.starts_with(&before), "{typed_so_far:?}");
                }
                let mut fresh = Mini::default();
                mini_open(&mut fresh, "Node: ", &typed_so_far, cands(&names), false, false);
                assert_eq!(rows(&m), rows(&fresh), "{typed_so_far:?}");
            }
        }
        // each growth narrows from the rows before it: a letter, a space, a letter after a space
        let mut m = Mini::default();
        mini_open(&mut m, "Node: ", "", cands(&names), false, false);
        typed(&mut m, "gar");
        let pool_gar = m.pool.clone();
        assert_eq!(m.last, b"gar");
        typed(&mut m, " ");
        assert!(m.pool.iter().all(|i| pool_gar.contains(i)));
        let pool_space = m.pool.clone();
        assert_eq!(m.last, b"gar ");
        typed(&mut m, "p");
        assert!(m.pool.iter().all(|i| pool_space.contains(i)));
        assert!(m.pool.len() < pool_space.len());
        // (a row a narrowed search could not see is never found: the pool is all it reads)
        m.pool.retain(|&i| names[i] != "Garden plan");
        typed(&mut m, "l");
        assert!(!rows(&m).contains(&"Garden plan".to_string()));
    }

    // The caret moved inside the input finds the rows again with basic's `point` (what is after the caret found
    // after what is before it) and emacs22 (what is before the caret) when nothing else is; back at the end, the
    // input as typed.
    #[test]
    fn the_caret_inside_the_input() {
        let mut m = Mini::default();
        mini_open(&mut m, "Node: ", "", cands(&["Garden plan", "Garden", "Gardens of plenty"]), false, false);
        typed(&mut m, "garplan");
        assert!(rows(&m).is_empty());
        for _ in 0..4 {
            assert_eq!(mini_key(&mut m, Some("C-b"), 48, 1, 10), MiniDid::Moved);
        }
        assert_eq!(rows(&m), ["Garden plan"]);
        assert_eq!(mini_key(&mut m, Some("C-b"), 48, 1, 10), MiniDid::Moved);
        // (gar before the caret, rplan after it: nothing; emacs22's "ga")
        assert_eq!(rows(&m), ["Garden plan", "Garden", "Gardens of plenty"]);
        assert_eq!(mini_key(&mut m, Some("C-e"), 18, 1, 10), MiniDid::Moved);
        assert!(rows(&m).is_empty());
        // a caret moved with the input found as typed both sides: nothing found again
        mini_set_input(&mut m, "gar ");
        let shown = m.shown.clone();
        m.sel = 1;
        assert_eq!(mini_key(&mut m, Some("C-b"), 48, 1, 10), MiniDid::Moved);
        assert_eq!((m.shown.clone(), m.sel), (shown, 1));
    }

    // A display template's row (#610): its gray spans drawn in the note's gray, the rest in black; the [Create] row
    // compares the input with the node's name, not the row's text.
    #[test]
    fn a_look_draws_its_gray_spans() {
        assert_eq!(font_init(), 0);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 900, 80), 0);
        canvas_fill(&mut c, Rect::new(0, 0, 900, 80), 255);
        let l = Look { shown: "Title #tag".into(), gray: vec![(6, 10)], name: "Title".into() };
        let r = Rect::new(0, 0, 900, 80);
        // (a look with no text of its own draws its candidate's)
        draw_look(&mut c, r, 40.0, &Look { shown: String::new(), ..l.clone() }, "Title #tag");
        let x_of = |s: &str| font_measure(FontFace::Fixed, 40.0, s);
        let darkest = |c: &Canvas, x0: i32, x1: i32| (0..c.h).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| c.px[(y * c.stride + x) as usize]).min().unwrap();
        assert!(darkest(&c, 0, x_of("Title")) < 0x20);
        let g = darkest(&c, x_of("Title "), x_of("Title #tag"));
        assert!((0x60..=0x78).contains(&g), "{g:#x}");
        let mut m = Mini::default();
        mini_open(&mut m, "Node: ", "", cands(&["Title    #tag"]), true, false);
        mini_set_looks(&mut m, Some(Rc::new(vec![l])));
        typed(&mut m, "Title");
        assert_eq!(rows(&m), ["Title #tag"]);
        assert!(!m.create_row);
    }

    // A command that creates offers "[Create] <input>" when no candidate is the input, and RET with nothing found
    // creates; a candidate that is the input takes no Create row.
    #[test]
    fn the_create_row() {
        let mut m = Mini::default();
        mini_open(&mut m, "Node: ", "", cands(&["Waves", "Wavelets"]), true, false);
        typed(&mut m, "Wav");
        assert_eq!(rows(&m), ["Waves", "Wavelets", "[Create] Wav"]);
        assert_eq!(mini_count(&m), "1/3");
        assert_eq!(mini_ret(&m), MiniEnd::Pick(0, "Waves".into()));
        mini_move(&mut m, 5, 10);
        assert_eq!(m.sel, 2);
        assert_eq!(mini_ret(&m), MiniEnd::Create("Wav".into()));
        mini_set_input(&mut m, "Waves");
        assert_eq!(rows(&m), ["Waves"]);
        mini_set_input(&mut m, "Tides");
        assert_eq!(rows(&m), ["[Create] Tides"]);
        assert_eq!(mini_ret(&m), MiniEnd::Create("Tides".into()));
    }

    // A yes-or-no question: RET alone takes the selected row (no, the first, or yes moved to); anything typed is the
    // answer as typed, so `y` (whose row is yes) is not yes.
    #[test]
    fn a_yes_or_no_takes_what_is_typed() {
        let mut m = Mini::default();
        mini_open(&mut m, "Delete a.org? (yes or no) ", "", cands(&["no", "yes"]), false, false);
        m.yes_no = true;
        assert_eq!(mini_ret(&m), MiniEnd::Pick(0, "no".into()));
        mini_move(&mut m, 1, 10);
        assert_eq!(mini_ret(&m), MiniEnd::Pick(1, "yes".into()));
        typed(&mut m, "y");
        assert_eq!(rows(&m), ["yes"]);
        assert_eq!(mini_ret(&m), MiniEnd::Input("y".into()));
        mini_set_input(&mut m, " yes ");
        assert_eq!(mini_ret(&m), MiniEnd::Input("yes".into()));
    }

    // C-n and C-p move the selection and stop at the ends; paging moves by the rows shown, the first row drawn
    // following.
    #[test]
    fn moving_and_paging() {
        let names: Vec<String> = (0..25).map(|i| format!("n{i:02}")).collect();
        let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        let mut m = Mini::default();
        mini_open(&mut m, "M-x ", "", cands(&refs), false, false);
        assert_eq!(mini_key(&mut m, Some("C-p"), 0, 0, 10), MiniDid::Nothing);
        assert_eq!(mini_key(&mut m, Some("C-n"), 0, 0, 10), MiniDid::Moved);
        assert_eq!((m.sel, m.top), (1, 0));
        mini_key(&mut m, Some("C-v"), 0, 0, 10);
        assert_eq!((m.sel, m.top), (11, 2));
        mini_key(&mut m, Some("<next>"), 0, 0, 10);
        mini_key(&mut m, Some("<next>"), 0, 0, 10);
        assert_eq!((m.sel, m.top), (24, 15));
        assert_eq!(mini_count(&m), "25/25");
        mini_key(&mut m, Some("M-v"), 0, 0, 10);
        assert_eq!((m.sel, m.top), (14, 14));
        assert_eq!(mini_ret(&m), MiniEnd::Pick(14, "n14".into()));
    }

    // Tab completes the common prefix of the candidates that start with the input.
    #[test]
    fn tab_completes_the_common_prefix() {
        let mut m = Mini::default();
        mini_open(&mut m, "M-x ", "", cands(&["org-roam-node-find", "org-roam-node-insert", "org-todo", "find-file"]), false, false);
        typed(&mut m, "org-r");
        assert_eq!(mini_key(&mut m, Some("TAB"), 15, 0, 10), MiniDid::Edited);
        assert_eq!(m.input.text(), "org-roam-node-");
        assert_eq!(mini_key(&mut m, Some("TAB"), 15, 0, 10), MiniDid::Nothing);
        mini_set_input(&mut m, "ORG-T");
        mini_complete(&mut m);
        assert_eq!(m.input.text(), "org-todo");
    }

    // Keys edit the line; M-RET takes the input as typed; C-g quits; a y-or-n question answers only y, n and C-g.
    #[test]
    fn keys_and_questions() {
        let mut m = Mini::default();
        mini_open(&mut m, "Node: ", "Wa", cands(&["Waves"]), true, false);
        assert_eq!(m.input.caret(), 2);
        assert_eq!(mini_key(&mut m, Some("v"), 47, 0, 10), MiniDid::Edited);
        assert_eq!(m.input.text(), "Wav");
        assert_eq!(mini_key(&mut m, Some("DEL"), 14, 0, 10), MiniDid::Edited);
        assert_eq!(mini_key(&mut m, Some("C-a"), 30, 1, 10), MiniDid::Moved);
        assert_eq!(mini_key(&mut m, Some("C-k"), 37, 1, 10), MiniDid::Edited);
        assert_eq!(m.input.text(), "");
        typed(&mut m, "Wa");
        assert_eq!(mini_key(&mut m, Some("M-RET"), 28, 4, 10), MiniDid::End(MiniEnd::Input("Wa".into())));
        assert_eq!(mini_key(&mut m, Some("RET"), 28, 0, 10), MiniDid::End(MiniEnd::Pick(0, "Waves".into())));
        assert_eq!(mini_key(&mut m, Some("C-g"), 34, 1, 10), MiniDid::End(MiniEnd::Quit));
        let mut q = Mini::default();
        mini_open_yn(&mut q, "Save? (y or n) ", false);
        assert_eq!(mini_key(&mut q, Some("x"), 45, 0, 10), MiniDid::Nothing);
        assert_eq!(mini_key(&mut q, Some("RET"), 28, 0, 10), MiniDid::Nothing);
        assert_eq!(mini_key(&mut q, Some("y"), 21, 0, 10), MiniDid::End(MiniEnd::Pick(1, "y".into())));
        assert_eq!(mini_key(&mut q, Some("n"), 49, 0, 10), MiniDid::End(MiniEnd::Pick(0, "n".into())));
        assert_eq!(mini_key(&mut q, Some("C-g"), 34, 1, 10), MiniDid::End(MiniEnd::Quit));
        // the input holds MINI_INPUT_MAX bytes at most
        let mut l = Mini::default();
        mini_open(&mut l, "Link: ", &"a".repeat(300), Vec::new(), false, false);
        assert_eq!(l.input.len(), MINI_INPUT_MAX);
        assert_eq!(mini_key(&mut l, Some("b"), 48, 0, 10), MiniDid::Nothing);
    }
}
