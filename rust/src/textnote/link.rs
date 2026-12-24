//! Links in a text note (Rust only, issue #405): the list where a link's place is picked, which `[[` and Ctrl+K bring
//! (nodepick.rs: the one typed text on a page has), and the card of a link that is there already (linkcard.rs: the same).
//! Both come over the note and take every contact and key while they are up; a contact outside them closes them and does
//! nothing more. What a followed link opens is textnote.rs's follow_link.
//!
//! What is picked is written as the note's kind has it (notelink.rs): `[[id:..][Title]]` in an `.org` file,
//! `[Title](id:..)` in a `.md` or `.txt` one; a note with no ID by its path from this note's own folder.

use super::*;
use crate::nodepick::{nodepick_any, nodepick_close, nodepick_draw, nodepick_open, nodepick_pointer, nodepick_row, nodepick_tick, nodepick_top, NpList, NpRow};
use crate::notelink::{link_begun, link_piece, link_words};
use crate::pagetextlink::typed_place;
use crate::roam::{roam_create, roam_rel_from, NewNode, Template};
use crate::textview::{textdoc_replace, textview_lines_under, textview_link_touched, textview_takes_link};

/// The link the list finds a place for.
#[derive(Clone, Debug, Default)]
pub(super) struct LinkPick {
    /// what it takes the place of: the words selected, the word at the caret, the `[[` typed, or the link there was
    at: (usize, usize),
    /// what it is called; empty: as its place is
    words: String,
    /// `[[` was typed: what is typed in the list goes on behind it when the list is closed
    typed: bool,
    /// the on-screen keyboard was up as a line to compose, and is again after with what is on it
    line: bool,
    /// the undo step before the `[[` (History::stamp), so that one undo takes it back with the link
    stamp: Option<u64>,
    /// where the text was shown from before the list took room of it, and is again after
    top: usize,
}

/// The note's path in the notes folder; None for a note anywhere else.
fn rel_here(a: &mut App) -> Option<String> {
    note_rel(&st(a).path, &crate::roam::roam_dir()).map(str::to_string)
}

/// What the note can link to: a file only from inside the notes folder, where following one looks for it.
fn places(a: &mut App) -> NpList {
    let here = rel_here(a);
    NpList::All { files: here.is_some(), here: here.unwrap_or_default() }
}

fn with_list<R>(a: &mut App, f: impl FnOnce(&mut NodePick, &mut FindSheet, &mut App) -> R) -> R {
    let s = st(a);
    let (mut np, mut sheet) = (std::mem::take(&mut s.np), std::mem::take(&mut s.sheet));
    let r = f(&mut np, &mut sheet, a);
    (st(a).np, st(a).sheet) = (np, sheet);
    r
}

fn with_card<R>(a: &mut App, f: impl FnOnce(&mut LinkCard, &mut App) -> R) -> R {
    let mut card = std::mem::take(&mut st(a).card);
    let r = f(&mut card, a);
    st(a).card = card;
    r
}

/// The screen drawn again, all of it refreshed: the keyboard came or went, and the note's lines with it.
fn all_again(a: &mut App) {
    draw_all(a);
    touch_context(a);
    app_invalidate_all(a, RefreshMode::Ui);
}

/// What is under `r` drawn again, with what is over it.
fn draw_under(a: &mut App, r: Rect) {
    canvas_set_clip(&mut a.screen, r);
    draw_all(a);
    canvas_reset_clip(&mut a.screen);
}

// ---- the list ----

fn list_open(a: &mut App, mut pick: LinkPick) {
    let list = places(a);
    // (a line of the note stays in sight over it, where the screen has the room)
    let top = st(a).doc.view.body.y + ui_px(80.0);
    with_list(a, |np, f, a| nodepick_open(np, f, a, list, 0, top));
    let s = st(a);
    pick.top = textview_top(&s.doc);
    s.pick = Some(pick);
    s.hold = None;
    app_toast_dismiss(a);
    all_again(a);
}

/// `[` was just typed on a paired keyboard: the second of a `[[` where a link can be brings the list.
pub(super) fn begun(a: &mut App) {
    let list = places(a);
    let s = st(a);
    let at = s.doc.buf.caret();
    if s.doc.readonly || s.doc.buf.anchor() != at || !link_begun(s.doc.buf.text(), at) || !textview_takes_link(&mut s.doc, at - 2, at, "", "[[x]]") || !nodepick_any(&list) {
        return;
    }
    let stamp = s.doc.hist.split_typed(2);
    list_open(a, LinkPick { at: (at - 2, at), typed: true, stamp, ..Default::default() });
}

/// The same typed at the end of the on-screen keyboard's line: the line goes into the note, and the list takes the
/// keyboard's place. Whether it did.
pub(super) fn begun_on_line(a: &mut App) -> bool {
    let list = places(a);
    let s = st(a);
    let line = s.kb.text.as_str().to_string();
    let (from, to) = s.doc.buf.selection();
    if s.doc.readonly || s.kb.caret as usize != line.len() || !link_begun(&line, line.len()) {
        return false;
    }
    let lead = &line[..line.len() - 2];
    if !textview_takes_link(&mut s.doc, from, to, lead, "[[x]]") || !nodepick_any(&list) {
        return false;
    }
    put_line(s, lead);
    let stamp = Some(s.doc.hist.stamp());
    put_line(s, "[[");
    line_emptied(&mut s.kb);
    let line = line_away(s);
    let at = s.doc.buf.caret();
    list_open(a, LinkPick { at: (at - 2, at), typed: true, line, stamp, ..Default::default() });
    true
}

/// The line to compose makes room for the list; whether it was up.
fn line_away(s: &mut TextNoteState) -> bool {
    let was = s.kb.open;
    keyboard_close(&mut s.kb);
    // (the key that brought the list is let go where this keyboard is not)
    s.kb.pressed_key = -1;
    was
}

/// Ctrl+K: the card of the link at the caret, or in the selection; else the list, for the words selected (of several lines
/// the first), for the word at the caret, or with neither for a link called as its place is.
pub(super) fn link_key(a: &mut App) {
    let list = places(a);
    let s = st(a);
    s.hold = None;
    let (from, to) = s.doc.buf.selection();
    if let Some(at) = textview_link_touched(&mut s.doc, from, to) {
        card_open(a, at);
        return;
    }
    let at = link_words(s.doc.buf.text(), from, to);
    let words = s.doc.buf.text()[at.0..at.1].to_string();
    if !s.doc.readonly && textview_takes_link(&mut s.doc, at.0, at.1, "", "[[x]]") && nodepick_any(&list) {
        let line = line_away(s);
        list_open(a, LinkPick { at, words, line, ..Default::default() });
    }
}

/// The list closed with nothing picked (its Cancel, Esc, a contact outside it): the text as it was typed, and what was
/// typed in the list on behind the `[[`.
pub(super) fn list_close(a: &mut App) {
    list_drop(a);
    all_again(a);
}

/// The same with nothing drawn: the note is being left.
pub(super) fn list_drop(a: &mut App) {
    let s = st(a);
    let Some(pick) = s.pick.take() else { return };
    let typed = s.sheet.kb.text.as_str().to_string();
    list_gone(s, &pick);
    if pick.typed && !typed.is_empty() {
        put_line(s, &typed);
        if let Some(stamp) = pick.stamp {
            s.doc.hist.join_since(stamp);
        }
    }
}

fn list_gone(s: &mut TextNoteState, pick: &LinkPick) {
    s.pick = None;
    nodepick_close(&mut s.np);
    keyboard_close(&mut s.sheet.kb);
    s.sheet = FindSheet::default();
    s.kb.open = pick.line;
    s.show_from = (pick.top <= pick.at.0).then_some((pick.top, true));
}

/// A row of the list: the link to it in the place it was picked for, one undo step with the `[[`. A link that cannot be
/// written is told, and the list stays.
fn list_picked(a: &mut App, row: &NpRow) {
    let Some(pick) = st(a).pick.clone() else { return };
    let dir = rel_here(a).unwrap_or_default().rsplit_once('/').map_or(String::new(), |(d, _)| d.to_string());
    let place = match row {
        NpRow::Create(title) => note_made(a, title),
        NpRow::File(rel) => row.link().map(|(_, name)| (LinkTo::File(roam_rel_from(&dir, rel), None), name)),
        _ => row.link(),
    };
    let s = st(a);
    let link = place.and_then(|(to, name)| link_piece(&to, if pick.words.is_empty() { &name } else { &pick.words }, s.doc.dialect));
    let fits = |s: &mut TextNoteState, link: &str| textview_takes_link(&mut s.doc, pick.at.0, pick.at.1, "", link) && textdoc_replace(&mut s.doc, pick.at.0, pick.at.1, link, now_ms());
    if !link.is_some_and(|link| fits(s, &link)) {
        app_toast(a, tr("Couldn't save link."), 3000);
        return;
    }
    if let Some(stamp) = pick.stamp {
        s.doc.hist.join_since(stamp);
    }
    s.dirty = true;
    s.edited_at = now_ms();
    list_gone(s, &pick);
    all_again(a);
    if let NpRow::Create(title) = row {
        app_toast(a, &cformat!(tr("Linked to new note «%s»."), title.as_str()), 3000);
    }
}

/// A new note called `title`, of the same kind as this one, for a link to it. None when it was not made.
fn note_made(a: &mut App, title: &str) -> Option<(LinkTo, String)> {
    let s = st(a);
    // (its link has room, or the note would be left with none to it)
    if s.doc.buf.len() + 2 * title.len() + 64 > TEXT_MAX {
        return None;
    }
    let template = if s.doc.dialect == Dialect::Org { Template::Default } else { Template::Markdown };
    match roam_create(&NewNode { title: title.to_string(), template, ..Default::default() }) {
        Ok(c) => Some((LinkTo::Node(c.id), title.to_string())),
        Err(e) => {
            qlog!("text note: a note to link to was not made (%s)", format!("{e:?}").as_str());
            None
        }
    }
}

fn list_result(a: &mut App, r: FsResult, d: Rect) {
    match r {
        FsResult::Go(i) => {
            if let Some(row) = nodepick_row(&st(a).np, i).cloned() {
                list_picked(a, &row);
            }
        }
        FsResult::Close => list_close(a),
        FsResult::Changed => {
            let rows = st(a).sheet.rows_dirty;
            findsheet_typed(a, rows, d, draw_under);
        }
        _ => app_invalidate(a, d, RefreshMode::Fast),
    }
}

// ---- the card ----

/// The card of the link that starts at `at`: Open, Change where it goes... and Remove link; of a note that is only read,
/// Open alone.
pub(super) fn card_open(a: &mut App, at: usize) {
    let s = st(a);
    let Some(l) = link_at(s.doc.buf.text(), at, s.doc.dialect) else { return };
    linkcard_set_typed(&mut s.card, 0, TypedLink::default(), &typed_place(&l.to), -1, s.doc.readonly);
    card_shown(a, at);
}

/// The card of a web address, the link to it at `at`: the address and its code for a phone's camera.
pub(super) fn card_web(a: &mut App, at: usize, address: &str) {
    linkcard_set_web(&mut st(a).card, 0, 0, address);
    card_shown(a, at);
}

fn card_shown(a: &mut App, at: usize) {
    st(a).card_at = at;
    st(a).hold = None;
    draw(a);
    let r = st(a).card.band;
    app_invalidate(a, r, RefreshMode::Ui);
}

/// The card goes; whether there was one.
pub(super) fn card_close(a: &mut App) -> bool {
    let s = st(a);
    if !s.card.open {
        return false;
    }
    let r = s.card.band;
    s.card = LinkCard::default();
    draw_under(a, r);
    app_invalidate(a, r, RefreshMode::Ui);
    true
}

fn card_result(a: &mut App, r: LcResult, d: Rect) {
    let LcResult::Row(row) = r else {
        app_invalidate(a, d, RefreshMode::Ui);
        return;
    };
    let at = st(a).card_at;
    card_close(a);
    let s = st(a);
    let text = s.doc.buf.text();
    let Some(l) = link_at(text, at, s.doc.dialect) else { return };
    let words = l.desc.or(if matches!(l.to, LinkTo::Title(_)) { Some(l.target) } else { None }).map_or(String::new(), |(x, y)| text[x..y].to_string());
    match row {
        CardRow::Open => follow_link(a, at),
        CardRow::Retarget => {
            let line = line_away(s);
            list_open(a, LinkPick { at: (l.start, l.end), words: words_plain(&words), line, ..Default::default() });
        }
        CardRow::Delete => {
            let w = l.desc.unwrap_or(l.target);
            let words = text[w.0..w.1].to_string();
            let done = textdoc_replace(&mut s.doc, l.start, l.end, &words, now_ms());
            after(a, if done { Did::Edited } else { Did::Nothing });
        }
        _ => {}
    }
}

/// A link's words as they read, without what Markdown puts before a bracket in them.
fn words_plain(words: &str) -> String {
    words.replace("\\[", "[").replace("\\]", "]")
}

/// Where the card goes: under its link, or over it where there is no room under it; and the band it takes, with the lines it
/// meets.
fn card_place(a: &mut App) {
    let top = status_zone(a).h;
    let (aw, ah, m, gap) = (a.w, a.h, ui_px(20.0), ui_px(12.0));
    let s = st(a);
    let parts = textview_links(&s.doc).into_iter().filter(|(_, at)| *at == s.card_at);
    let link = parts.fold(RECT_EMPTY, |u, (r, _)| rect_union(u, r));
    let (w, h) = linkcard_size(&s.card);
    // (above the keyboard while the line is composed, when it fits there at all)
    let floor = if s.kb.open && s.kb.area.y - top > h + 2 * m { s.kb.area.y } else { ah };
    let (under, over) = (link.y + link.h + gap, link.y - gap - h);
    let y = if under + h <= floor - m || over < top + m { under.min(floor - m - h) } else { over };
    s.card.rect = Rect::new(clampi(link.x, m, aw - w - m), y.max(top), w, h);
    s.card.band = rect_union(s.card.rect, textview_lines_under(&s.doc, s.card.rect));
}

// ---- the screen's, while one of them is up ----

/// The list or the card drawn over the note (draw_all's last).
pub(super) fn draw(a: &mut App) {
    let (aw, ah) = (a.w, a.h);
    let full = Rect::new(0, 0, aw, ah);
    if let Some(top) = list_top(a) {
        // (a small screen sideways: the list comes over the header, which goes whole)
        if top < st(a).doc.view.body.y {
            let status = status_zone(a).h;
            gui_ground(&mut a.screen, aw, ah, Rect::new(0, status, aw, ah - status));
        }
        with_list(a, |np, f, a| nodepick_draw(np, f, a, full));
    } else if st(a).card.open {
        card_place(a);
        let s = st(a);
        let lines = textview_lines_under(&s.doc, s.card.rect);
        gui_ground(&mut a.screen, aw, ah, lines);
        with_card(a, |c, a| linkcard_draw(c, a, &NotebookInfo::default(), &Nav::default()));
    }
}

/// Where the note's lines end above the list, however many rows it has: they stay where they are as it is typed in.
pub(super) fn list_top(a: &mut App) -> Option<i32> {
    st(a).pick.as_ref()?;
    Some(with_list(a, |np, f, a| nodepick_top(np, f, a)))
}

/// A paired keyboard's key while the list or the card is up; false: neither is, or the card is gone and the key is the
/// note's. The list's keyboard takes what types and edits (Enter its Done, Esc its Cancel). Esc closes the card, and any
/// other key of the note's closes it and does what it does.
pub(super) fn key(a: &mut App, ev: &InEvent) -> bool {
    if st(a).pick.is_some() {
        if let Some(input) = keyboard_key_input(ev.value, ev.key_mods) {
            app_type_text(a, input);
        }
        return true;
    }
    if !st(a).card.open {
        return false;
    }
    if ev.value == 1 {
        card_close(a);
        return true;
    }
    if edit_key_of(ev.value, ev.key_mods).is_some() || link_key_of(ev) {
        card_close(a);
    }
    false
}

/// The card, if it is up, goes: something is typed.
pub(super) fn card_away(a: &mut App) {
    if st(a).card.open {
        card_close(a);
    }
}

/// Ctrl+K (or Cmd+K), as in typed text on a page.
pub(super) fn link_key_of(ev: &InEvent) -> bool {
    let has = |m: i32| ev.key_mods & m as u32 != 0;
    ev.value == 37 && (has(KEYMOD_CTRL) || has(KEYMOD_META)) && !has(KEYMOD_ALT) && !has(KEYMOD_SHIFT)
}

/// A contact that comes down while the list or the card is up: theirs, or outside them, where it closes them (a pen at
/// once, a finger as it lifts from a tap). None: neither is up.
pub(super) fn contact(a: &mut App, ev: &InEvent, pen: bool) -> Option<Drag> {
    let (x, y) = (ev.x as i32, ev.y as i32);
    let s = st(a);
    if s.pick.is_some() {
        if rect_contains(s.sheet.kb.area, x, y) || rect_contains(s.sheet.rect, x, y) {
            list_contact(a, 0, ev);
            return Some(Drag::List);
        }
    } else if s.card.open {
        if rect_contains(s.card.rect, x, y) {
            let mut d = RECT_EMPTY;
            with_card(a, |c, a| linkcard_pointer(c, a, 0, ev, &mut d));
            return Some(Drag::Card);
        }
    } else {
        return None;
    }
    if pen {
        outside(a);
    }
    Some(Drag::Outside)
}

pub(super) fn outside(a: &mut App) {
    if st(a).pick.is_some() {
        list_close(a);
    } else {
        card_close(a);
    }
}

pub(super) fn list_contact(a: &mut App, phase: i32, ev: &InEvent) {
    let mut d = RECT_EMPTY;
    let r = with_list(a, |np, f, a| nodepick_pointer(np, f, a, phase, ev, &mut d));
    list_result(a, r, d);
}

pub(super) fn card_contact(a: &mut App, phase: i32, ev: &InEvent) {
    let mut d = RECT_EMPTY;
    let r = with_card(a, |c, a| linkcard_pointer(c, a, phase, ev, &mut d));
    if touch_cancelled(ev) {
        app_invalidate(a, d, RefreshMode::Fast);
    } else if phase == 2 {
        card_result(a, r, d);
    }
}

pub(super) fn tick(a: &mut App, now: u32) {
    if st(a).pick.is_some() {
        let r = with_list(a, |np, f, a| nodepick_tick(np, f, a, now));
        if r != FsResult::None {
            list_result(a, r, RECT_EMPTY);
        }
    }
    // a finger, or the pen, held still on a link: its card (a contact that went on a link came down on `held`)
    let s = st(a);
    let still = matches!(s.drag, Drag::Finger | Drag::Select) && !s.press.moved && now.wrapping_sub(s.press.t0) >= HOLD_MS;
    if let Some(at) = s.held.filter(|_| still) {
        s.drag = Drag::None;
        s.held = None;
        card_open(a, at);
    }
}
