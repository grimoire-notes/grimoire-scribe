//! The editing core of a text typed in Grimoire (Rust only, issue #405): what each key does to the text, its caret and
//! its undo. Text notes and Grimacs's buffers (textview.rs) and a page's typed text (editor/texttool.rs) all go through
//! it, so a key and a shortcut are the same in each. It draws nothing and knows no screen: a host gives it the text
//! (textedit.rs TextBuf), the undo steps (History) and the layout with what measured it, whose paragraphs say (EditFmt)
//! whether they are a list's and what they leave open below them.

use crate::notemd::{md_emphasis, md_enter, md_indent_by, Carry, Edits, Enter, LineKind, INDENT};
use crate::orgline::{org_emphasis, org_enter, ORG_INDENT};
use crate::prelude::*;
use crate::textedit::{move_home_end, move_line, EditKind, History, Sel, Shaper, TextBuf, TextLayout, TEXT_MAX};

/// How a document's text is read: Markdown (`.md`, `.txt`), or Org (`.org`); or Fixed, a generated text read as
/// nothing but its characters, every line in the fixed face (Grimacs's dread listing, whose columns line up).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dialect {
    #[default]
    Md,
    Org,
    Fixed,
}

/// What the core asks of a paragraph's look.
pub trait EditFmt {
    /// it is a list's item (Tab moves it a level in)
    fn in_list(&self) -> bool;
    /// what it leaves open for the paragraph after it (a code fence, the front matter, an Org block)
    fn leaves(&self) -> Carry;
}

// ---- keys ----

/// What a key does on a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKey {
    /// what keyboard_key_input says: a character, Backspace, Left, Right, Home, End (Shift: selecting), Ctrl with A,
    /// C, X and V, Esc (Cancel) and Enter (Done, a line break here)
    Kb(KbInput),
    Up(bool),
    Down(bool),
    WordLeft(bool),
    WordRight(bool),
    DocStart(bool),
    DocEnd(bool),
    PageUp,
    PageDown,
    Tab,
    Delete,
    DeleteWordBack,
    DeleteWordForward,
    Save,
    Undo,
    Redo,
    /// Shift+Tab: the lines touched one level out
    Outdent,
    /// Ctrl+B and Ctrl+I: the selection's `**` or `*` on or off
    Bold,
    Italic,
    /// Ctrl+F: the find line
    Find,
}

impl EditKey {
    /// A held key acts again (hidkeys drops the kernel's repeat): what types, deletes, indents or moves the caret, and
    /// undo and redo (as a desktop's do).
    pub fn repeats(self) -> bool {
        match self {
            EditKey::Kb(k) => matches!(k, KbInput::Char(_) | KbInput::Backspace | KbInput::Left(_) | KbInput::Right(_) | KbInput::Done),
            EditKey::Save | EditKey::DocStart(_) | EditKey::DocEnd(_) | EditKey::Bold | EditKey::Italic | EditKey::Find => false,
            _ => true,
        }
    }
}

/// What a paired keyboard's key (Linux evdev code, KEYMOD_* bits) does on a document: keyboard_key_input's keys, and
/// the document's own: Up and Down (103, 108), Page Up and Page Down (104, 109), Tab and Shift+Tab (15), Delete (111);
/// Ctrl or Alt with Left and Right (105, 106) a word, and with Backspace and Delete (14, 111) a word (Meta too, as
/// Cmd); Meta alone with Left and Right the visual line's start and end (Home's and End's), and with Up and Down the
/// document's start and end; Ctrl (or Cmd) with Home and End (102, 107) the document's start and end, with S (31) a
/// save, with Z (44) undo, with Shift and Z, or with Y (21), redo, with B (48) and I (23) bold and italic, with F (33)
/// the find line. Ctrl and Alt together (AltGr on many layouts) is none of these. None for any other key, which goes
/// on to the shortcuts.
pub fn edit_key_of(code: i32, mods: u32) -> Option<EditKey> {
    let has = |m: i32| mods & m as u32 != 0;
    let (shift, ctrl, alt, meta) = (has(KEYMOD_SHIFT), has(KEYMOD_CTRL), has(KEYMOD_ALT), has(KEYMOD_META));
    let plain = !ctrl && !alt && !meta;
    // Ctrl or Cmd: the edit keys, as every keyboard of Grimoire's has them
    let cmd = (ctrl || meta) && !alt;
    // by word: Ctrl, or Alt as a Mac's Option (not both: AltGr), and Ctrl with Cmd as before
    let word = (ctrl != alt && !meta) || (ctrl && meta && !alt);
    // by line: Meta alone, as a Mac's Cmd
    let line = meta && !ctrl && !alt;
    Some(match code {
        103 if plain => EditKey::Up(shift),
        108 if plain => EditKey::Down(shift),
        103 if line => EditKey::DocStart(shift),
        108 if line => EditKey::DocEnd(shift),
        104 if plain => EditKey::PageUp,
        109 if plain => EditKey::PageDown,
        15 if plain && !shift => EditKey::Tab,
        15 if plain => EditKey::Outdent,
        111 if word || line => EditKey::DeleteWordForward,
        111 if plain => EditKey::Delete,
        14 if word || line => EditKey::DeleteWordBack,
        105 if line => EditKey::Kb(KbInput::Home(shift)),
        106 if line => EditKey::Kb(KbInput::End(shift)),
        105 if word => EditKey::WordLeft(shift),
        106 if word => EditKey::WordRight(shift),
        102 if cmd => EditKey::DocStart(shift),
        107 if cmd => EditKey::DocEnd(shift),
        31 if cmd => EditKey::Save,
        44 if cmd && !shift => EditKey::Undo,
        44 if cmd => EditKey::Redo,
        21 if cmd && !shift => EditKey::Redo,
        48 if cmd && !shift => EditKey::Bold,
        23 if cmd && !shift => EditKey::Italic,
        33 if cmd && !shift => EditKey::Find,
        _ => return keyboard_key_input(code, mods).map(EditKey::Kb),
    })
}

/// What a paired keyboard's key makes the lines at the caret, on a page's typed text and in a Markdown note: Ctrl (or
/// Cmd) with 1, 2 and 3 (codes 2 to 4) a heading, with 0 (11) plain lines, with L (38) a list, with Shift and L tasks
/// (each again: plain lines, notemd.rs md_lines_key).
pub fn lines_key_of(code: i32, mods: u32) -> Option<LineKind> {
    let has = |m: i32| mods & m as u32 != 0;
    if !(has(KEYMOD_CTRL) || has(KEYMOD_META)) || has(KEYMOD_ALT) {
        return None;
    }
    Some(match (code, has(KEYMOD_SHIFT)) {
        (2..=4, false) => LineKind::Heading((code - 1) as u8),
        (11, false) => LineKind::Plain,
        (38, false) => LineKind::Item,
        (38, true) => LineKind::Task,
        _ => return None,
    })
}

/// What an edit made by `key` from the caret and selection `before` is to undo: typing, a run of Backspace or of
/// Delete (each with nothing selected), or a step of its own.
pub(crate) fn edit_kind(key: EditKey, before: Sel) -> EditKind {
    let none = before.caret == before.anchor;
    match key {
        EditKey::Kb(KbInput::Char(_) | KbInput::Text(_)) => EditKind::Type,
        EditKey::Kb(KbInput::Backspace) if none => EditKind::Back,
        EditKey::Delete if none => EditKind::Forward,
        _ => EditKind::Other,
    }
}

// ---- editing ----

/// The caret's paragraph: where it starts and ends in the text.
pub(crate) fn para_around(text: &str, at: usize) -> (usize, usize) {
    let s = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let e = text[at..].find('\n').map_or(text.len(), |i| at + i);
    (s, e)
}

/// What the paragraph above the one that holds `at` leaves open (a code fence, the front matter, an Org block or
/// drawer), the layout as the text is now: `top` for the text's first paragraph.
pub(crate) fn carry_above<F: EditFmt + Clone + PartialEq + std::fmt::Debug>(lay: &TextLayout<F>, at: usize, top: Carry) -> Carry {
    match lay.para_of(at).checked_sub(1).and_then(|i| lay.paras.get(i)) {
        Some(p) => p.fmt.leaves(),
        None => top,
    }
}

/// Enter: a line break at the caret (in place of a selection), a list's marker carried on to the new line, or on
/// an empty item its marker taken away (ending the list); inside a code fence or an Org block (`open`, what the
/// paragraph above the caret's leaves open) and on an Org heading a plain line break.
pub(crate) fn newline(buf: &mut TextBuf, open: Carry, dialect: Dialect) -> bool {
    if buf.has_selection() {
        return buf.replace_selection("\n");
    }
    let at = buf.caret();
    let (ps, pe) = para_around(buf.text(), at);
    let line = &buf.text()[ps..pe];
    let enter = if dialect == Dialect::Org { org_enter(line, at - ps, open) } else { md_enter(line, at - ps, open) };
    match enter {
        Enter::Plain => buf.replace_selection("\n"),
        Enter::Continue(m) => buf.replace_selection(&format!("\n{m}")),
        Enter::End => {
            buf.set_caret(ps, false);
            buf.set_caret(pe, true);
            buf.replace_selection("")
        }
    }
}

/// Edits of notemd's (Tab, Shift+Tab, Ctrl+B, Ctrl+I: from the text's end to its start) made to buf, each a
/// replacement of its own (one undo step together, History::record), and the selection they leave set. False, and
/// nothing changed, when there are none or they would take the text past TEXT_MAX.
pub(crate) fn apply_edits(buf: &mut TextBuf, e: Option<Edits>) -> bool {
    let Some(e) = e else { return false };
    let grow: i64 = e.edits.iter().map(|d| d.ins.len() as i64 - d.del as i64).sum();
    if buf.text().len() as i64 + grow > TEXT_MAX as i64 {
        return false;
    }
    for d in &e.edits {
        buf.set_caret(d.at, false);
        buf.set_caret(d.at + d.del, true);
        buf.replace_selection(d.ins);
    }
    buf.set_sel(Sel { caret: e.caret, anchor: e.anchor, at_end: false });
    true
}

/// What a key did; Save and Find are asks the host answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Nothing,
    Edited,
    Undone,
    Moved,
    Esc,
    Save,
    Find,
}

/// What a text's host hands the core for one key.
pub struct EditParts<'a, S: Shaper> {
    pub buf: &'a mut TextBuf,
    pub hist: &'a mut History,
    /// the layout as the text is now (TextLayout::sync), for the moves by visual line, and what made it
    pub lay: &'a TextLayout<S::Fmt>,
    pub sh: &'a S,
    /// what is open above the text's first paragraph (a note's front matter; nothing in a page's box)
    pub top: Carry,
    pub readonly: bool,
    pub dialect: Dialect,
}

/// What a key does to the text. Page Up and Page Down are the host's, by what it shows.
pub fn edit_act<S: Shaper>(d: EditParts<S>, key: EditKey) -> Did
where
    S::Fmt: EditFmt,
{
    let edited = |changed: bool| if changed { Did::Edited } else { Did::Nothing };
    let undone = |changed: bool| if changed { Did::Undone } else { Did::Nothing };
    let moved = |changed: bool| if changed { Did::Moved } else { Did::Nothing };
    let EditParts { buf, hist, lay, sh, top, readonly: ro, dialect } = d;
    let org = dialect == Dialect::Org;
    // (a level of indent: Org's lists take two spaces, Markdown's four)
    let unit = if org { ORG_INDENT } else { INDENT };
    match key {
        EditKey::Save => Did::Save,
        EditKey::Find => Did::Find,
        EditKey::Kb(KbInput::Cancel) => Did::Esc,
        EditKey::Kb(KbInput::Char(c)) if !ro => edited(char::from_u32(c).is_some_and(|ch| buf.replace_selection(ch.encode_utf8(&mut [0u8; 4])))),
        // (what a keyboard typed since its last event, in its own layout: InType::Text)
        EditKey::Kb(KbInput::Text(s)) if !ro => edited(buf.replace_selection(s.as_str())),
        EditKey::Kb(KbInput::Backspace) if !ro => edited(buf.backspace()),
        EditKey::Kb(KbInput::Done) if !ro => {
            let open = carry_above(lay, buf.selection().0, top);
            edited(newline(buf, open, dialect))
        }
        EditKey::Tab if !ro => {
            // (a list item, or lines selected: indented; anywhere else a level of indent typed)
            let (anchor, caret) = (buf.anchor(), buf.caret());
            let item = lay.paras[lay.para_of(caret)].fmt.in_list();
            if anchor == caret && !item {
                edited(buf.replace_selection(unit))
            } else {
                let e = md_indent_by(buf.text(), anchor, caret, false, unit);
                edited(apply_edits(buf, e))
            }
        }
        EditKey::Outdent if !ro => {
            let e = md_indent_by(buf.text(), buf.anchor(), buf.caret(), true, unit);
            edited(apply_edits(buf, e))
        }
        EditKey::Bold | EditKey::Italic if !ro => {
            let bold = key == EditKey::Bold;
            let e = if org { org_emphasis(buf.text(), buf.anchor(), buf.caret(), if bold { b'*' } else { b'/' }) } else { md_emphasis(buf.text(), buf.anchor(), buf.caret(), if bold { "**" } else { "*" }) };
            edited(apply_edits(buf, e))
        }
        EditKey::Delete if !ro => edited(buf.delete_forward()),
        EditKey::DeleteWordBack if !ro => edited(buf.delete_word(false)),
        EditKey::DeleteWordForward if !ro => edited(buf.delete_word(true)),
        EditKey::Undo if !ro => undone(hist.undo(buf)),
        EditKey::Redo if !ro => undone(hist.redo(buf)),
        EditKey::Kb(KbInput::Left(x)) => moved(buf.move_char(true, false, x)),
        EditKey::Kb(KbInput::Right(x)) => moved(buf.move_char(false, false, x)),
        EditKey::WordLeft(x) => moved(buf.move_char(true, true, x)),
        EditKey::WordRight(x) => moved(buf.move_char(false, true, x)),
        EditKey::DocStart(x) => moved(buf.move_doc(false, x)),
        EditKey::DocEnd(x) => moved(buf.move_doc(true, x)),
        EditKey::Kb(KbInput::Home(x)) => moved(move_home_end(buf, lay, sh, false, x)),
        EditKey::Kb(KbInput::End(x)) => moved(move_home_end(buf, lay, sh, true, x)),
        EditKey::Up(x) => moved(move_line(buf, lay, sh, false, x)),
        EditKey::Down(x) => moved(move_line(buf, lay, sh, true, x)),
        EditKey::Kb(KbInput::SelectAll) => {
            let was = buf.selection();
            buf.select_all();
            moved(was != buf.selection())
        }
        EditKey::Kb(KbInput::Copy) => {
            if buf.has_selection() {
                keyboard_clipboard_set(buf.selected());
            }
            Did::Nothing
        }
        EditKey::Kb(KbInput::Cut) => {
            if !buf.has_selection() {
                return Did::Nothing;
            }
            keyboard_clipboard_set(buf.selected());
            if ro {
                Did::Nothing
            } else {
                edited(buf.replace_selection(""))
            }
        }
        EditKey::Kb(KbInput::Paste) if !ro => edited(buf.replace_selection(&keyboard_clipboard())),
        _ => Did::Nothing,
    }
}

/// An edit recorded as one undo step at `t` (ms), and a move of the caret ends the step typing was making.
pub fn edit_record(buf: &mut TextBuf, hist: &mut History, before: Sel, key: EditKey, did: Did, t: u32) {
    match did {
        Did::Edited => hist.record(buf, before, edit_kind(key, before), t),
        Did::Moved => hist.seal(),
        _ => {}
    }
}
