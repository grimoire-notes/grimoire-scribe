//! The links and the task boxes of a page's typed text under a finger or the pen (issue #405). A link is made of the
//! words selected in a box, or of the word at the caret, with the Link to... that a drawn link uses (editor.rs, linkbar.rs),
//! which for typed text offers a web address, a file of the notes and what was copied too. The box is left while the place
//! is chosen, and typed in again after, with the link in it. A link's card (linkcard.rs) opens it, sends it elsewhere or
//! takes it away; all of it is read from the text and written to the text.

use super::*;
use crate::nodepick::{nodepick_open_files, NpRow};
use crate::notelink::{link_text, links_in_line, LinkTo};
use crate::notemd::{md_lines_are, md_toggle, md_word};
use crate::textkeys::Dialect;

/// A link of a box's text that Link to... finds the place for.
#[derive(Clone, Debug)]
pub(super) struct TypedPick {
    /// the box as it was when it was left (id 0: it was on no page)
    b: TextBox,
    /// what the link takes the place of, bytes of its text
    at: (usize, usize),
    /// its words; empty: what the place is called
    words: String,
    /// the box was typed in, with this anchor and caret, and is again after
    resume: Option<(usize, usize)>,
    /// `[[` was typed: the list of notes came at once, and closing it goes back to the text
    pub(super) notes: bool,
}

// ---- the places ----

/// What a place is called: a page's name in the Index or its number, a note's title, a file's name, an address.
fn place_name(a: &App, to: &LinkTo) -> String {
    let s = ed_ref(a);
    match to {
        LinkTo::Title(t) => t.clone(),
        LinkTo::File(p, _) => p.rsplit('/').next().unwrap_or(p).trim_end_matches(".md").trim_end_matches(".org").to_string(),
        _ => match typed_target(to, &s.nb) {
            Some(t) if t == "index" => tr("The Index").to_string(),
            Some(t) if linkbar_is_node(&t) => linkbar_node_label(&t),
            Some(t) => match s.nb.page_ids.iter().position(|&p| t == format!("p{p}")) {
                Some(i) => {
                    let name = nav_name(&s.nav, s.nb.page_ids[i]);
                    if name.is_empty() { cformat!(tr("Page %d"), i as i32 + 1) } else { name.to_string() }
                }
                None => nav_target_label(&t).unwrap_or_else(|| tr("Page not here").to_string()),
            },
            None => match to {
                LinkTo::Web(u) => u.clone(),
                _ => tr("Page not here").to_string(),
            },
        },
    }
}

/// The link as the text has it. None: it would not read back as the same link.
fn piece(to: &LinkTo, words: &str) -> Option<String> {
    let whole = |t: &str| links_in_line(t, Dialect::Md).first().is_some_and(|l| (l.start, l.end) == (0, t.len()) && l.to == *to);
    // (an address with no words of its own is written as it is)
    if let LinkTo::Web(u) = to {
        if words == u && whole(u) {
            return Some(u.clone());
        }
    }
    Some(link_text(to, &words.replace('\n', " "), Dialect::Md)).filter(|t| whole(t))
}

/// A place in what was copied: a web address, or one link of a text.
fn copied() -> Option<(LinkTo, String)> {
    let t = keyboard_clipboard();
    let t = t.trim();
    if t.is_empty() || t.contains('\n') {
        return None;
    }
    if weblinks_address_ok(t.as_bytes()) {
        return Some((LinkTo::Web(t.to_string()), t.to_string()));
    }
    // (a target by itself, `grimoire:...` or `id:...`, reads as one between a link's brackets)
    for (text, own) in [(t.to_string(), true), (format!("[x]({t})"), false)] {
        if let [l] = links_in_line(&text, Dialect::Md).as_slice() {
            if (l.start, l.end) == (0, text.len()) && (own || !matches!(l.to, LinkTo::File(..) | LinkTo::Title(_))) {
                let words = l.desc.filter(|_| own).map_or(String::new(), |(x, y)| text[x..y].to_string());
                return Some((l.to.clone(), words));
            }
        }
    }
    None
}

/// An address as it was typed, with `https://` where nothing says how it is reached. None: it is no address.
fn address_of(typed: &str) -> Option<String> {
    let t = typed.trim();
    let whole = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    // (a name with no dot is a word, not a host)
    let host = whole.split("://").nth(1)?.split(['/', '?', '#', ':']).next()?;
    (host.contains('.') && !host.ends_with('.') && weblinks_address_ok(whole.as_bytes())).then_some(whole)
}

// ---- Link to... ----

/// The bar's Link, and Ctrl+K: the card of the link at the caret, or Link to... for what is selected (of several lines the
/// first), for the word at the caret, or with neither for a link called as its place is.
pub(super) fn typing_link_button(a: &mut App) {
    let Some((b, buf)) = typing_box(a) else { return };
    let (text, (from, to)) = (buf.text(), buf.selection());
    let touched = typing_link(a).or_else(|| text_links(text).into_iter().find(|l| l.at.start < to && from < l.at.end));
    if let Some(l) = touched {
        let t = TypedLink { text_box: b.id, nth: l.nth as u32 };
        text_card(a, t);
        return;
    }
    let at = if from < to {
        let end = text[from..to].find('\n').map_or(to, |i| from + i);
        let part = &text[from..end];
        let lead = part.len() - part.trim_start().len();
        (from + lead, (from + lead).max(end - (part.len() - part.trim_end().len())))
    } else {
        md_word(text, from).unwrap_or((from, from))
    };
    let words = text[at.0..at.1].to_string();
    typing_pick(a, at, words, false);
}

/// `[[` was just typed where a link can be: the list of notes, for the link it begins. Whether it came (there is no note
/// to link to, or the text is code).
pub(super) fn typing_brackets(a: &mut App) -> bool {
    let Some((_, buf)) = typing_box(a) else { return false };
    let (text, at) = (buf.text(), buf.caret());
    if buf.anchor() != at || !text[..at].ends_with("[[") || text[..at].ends_with("[[[") || md_lines_are(text, at, at).is_none() {
        return false;
    }
    if crate::roam::roam_candidates("", false).is_empty() {
        return false;
    }
    typing_pick(a, (at - 2, at), String::new(), true);
    true
}

/// The box typed in is left for Link to..., which finds the place of the link that takes the place of `at`.
fn typing_pick(a: &mut App, at: (usize, usize), words: String, notes: bool) {
    let Some((b, buf)) = typing_box(a) else { return };
    let pick = TypedPick { b: TextBox { text: buf.text().to_string(), ..b.clone() }, at, words, resume: Some((buf.anchor(), buf.caret())), notes };
    let (id, area) = (b.id, typing_area(a, at.0, at.1));
    text_leave(a);
    let area = area_left(a, id, at, area);
    pick_open(a, pick, area, "");
}

/// Where bytes `at` of box `id` are drawn now that it is typed in no more, its marks hidden (page px); `was` for a box
/// that is not on the page.
fn area_left(a: &App, id: u32, at: (usize, usize), was: Rect) -> Rect {
    let Some(l) = ed_ref(a).open_page().and_then(|p| page_text_layout(p, id, a.dpi)) else { return was };
    let r = if at.0 == at.1 { l.caret(at.0, false).unwrap_or(RECT_EMPTY) } else { l.rects(at.0, at.1).into_iter().fold(RECT_EMPTY, rect_union) };
    // (the outline round it is drawn inside: clear of the letters)
    if rect_is_empty(r) { was } else { rect_inflate(r, (a.dpi / 25.4 * 0.7) as i32) }
}

fn pick_open(a: &mut App, pick: TypedPick, area: Rect, current: &str) {
    let notes = pick.notes;
    ed(a).lm = LinkMaking { state: LmState::Pick, area, typed: Some(pick), ..Default::default() };
    let u = area_band(a);
    compose(a, u);
    app_invalidate(a, u, RefreshMode::Ui);
    let r = area_screen(ed_ref(a));
    if notes {
        ed(a).lt.top = linkbar_pick_docks_top(r.y + r.h / 2, a.h);
        node_pick_open(a);
    } else {
        lt_open_for(a, r.y + r.h / 2, current, false);
    }
}

/// Link to... for typed text: the chips a drawn link has no use for, after Somewhere Else and Note....
pub(super) fn pick_more(a: &App, lt: &mut LinkBar) {
    if ed_ref(a).lm.typed.is_none() {
        return;
    }
    let files = !crate::roam::roam_files().is_empty();
    linkbar_pick_add_typed(lt, files, copied().is_some());
}

/// A chip of pick_more's was tapped.
pub(super) fn pick_kind(a: &mut App, kind: PickKind) {
    match kind {
        PickKind::Web => web_ask(a),
        PickKind::File => file_ask(a),
        PickKind::Paste => {
            if let Some((to, words)) = copied() {
                let name = if words.is_empty() { place_name(a, &to) } else { words };
                text_linked(a, to, &name);
            }
        }
        _ => {}
    }
}

/// Web address...: a keyboard asks for it where New page... asks for a name.
fn web_ask(a: &mut App) {
    let dock = if ed_ref(a).lt.top { dock_top_y(a) } else { 0 };
    let screen = Rect { x: 0, y: 0, w: a.w, h: a.h };
    let s = ed(a);
    s.lm.state = LmState::Naming;
    s.lm.address = true;
    s.lt.hidden = true;
    // TRANSLATORS: the title of the keyboard that asks for the web address a link typed on a page goes to (about 1500 px
    // at 44 px).
    keyboard_open(&mut s.lm.kb, tr("Web address"), b"");
    keyboard_set_dock(&mut s.lm.kb, dock);
    s.lm.kb.area = keyboard_modal_rect_docked(screen, dock);
    let u = rect_union(s.lt.rect, s.lm.kb.area);
    compose(a, u);
    app_invalidate(a, u, RefreshMode::Ui);
}

/// Its Done.
pub(super) fn web_done(a: &mut App, typed: &str) {
    match address_of(typed) {
        Some(u) => {
            let s = ed(a);
            keyboard_close(&mut s.lm.kb);
            s.lm.state = LmState::Pick;
            text_linked(a, LinkTo::Web(u.clone()), &u);
        }
        None => {
            naming_back(a);
            // TRANSLATORS: a toast (about 1700 px at 44 px in bold, or two lines): what was typed as a web address is none.
            app_toast(a, tr("Not a web address."), 3000);
        }
    }
}

/// File...: the files of the notes, in the place of the list of notes.
fn file_ask(a: &mut App) {
    let dock = if ed_ref(a).lt.top { dock_top_y(a) } else { 0 };
    let s = ed(a);
    s.lt.hidden = true;
    let lt_rect = s.lt.rect;
    with_np(a, |np, f, a| nodepick_open_files(np, f, a, dock));
    compose(a, lt_rect);
    let r = find_draw(a, Rect { x: 0, y: 0, w: a.w, h: a.h });
    app_invalidate(a, rect_union(r, lt_rect), RefreshMode::Ui);
}

/// A row of the list of files.
pub(super) fn file_picked(a: &mut App, row: &NpRow) {
    if let NpRow::File(rel) = row {
        let to = LinkTo::File(rel.clone(), None);
        let name = place_name(a, &to);
        text_linked(a, to, &name);
    }
}

/// Link to... found a page, the Index or a note (links.ini's target) for typed text (editor.rs link_pick_as).
pub(super) fn text_picked(a: &mut App, target: &str, new_page: i32) {
    let nb = ed_ref(a).nb.id;
    let Some(to) = typed_to(target, nb.as_str()) else { return link_cancel(a) };
    recent_push(ed(a), target);
    let (s, name) = (ed_ref(a), place_name(a, &to));
    let i = nav_link_page(&NavLink { target: FixedStr::from_str(target), ..Default::default() }, &s.nb);
    let msg = pick_msg(ed(a), target, i, new_page);
    if text_linked(a, to, &name) {
        app_toast(a, &msg, 2500);
    }
}

/// The place is found: the link is in the text, and the box typed in again if it was. Whether it was written.
fn text_linked(a: &mut App, to: LinkTo, name: &str) -> bool {
    let Some(pick) = pick_done(a) else { return false };
    let words = if pick.words.trim().is_empty() { name } else { &pick.words };
    let Some(link) = piece(&to, words) else {
        resume(a, pick, None);
        app_toast(a, tr("Couldn't save link."), 3000);
        return false;
    };
    if pick.resume.is_some() {
        resume(a, pick, Some(&link));
        return true;
    }
    let text = format!("{}{}{}", &pick.b.text[..pick.at.0], link, &pick.b.text[pick.at.1..]);
    text_now(a, TextBox { text, ..pick.b })
}

/// Link to... goes, for the link of typed text it was for.
fn pick_done(a: &mut App) -> Option<TypedPick> {
    let u = lm_bounds(a);
    let pick = ed(a).lm.typed.take()?;
    lm_drop(ed(a));
    lm_close(a, u);
    Some(pick)
}

/// Link to... for typed text called off: the box is typed in again if it was. False when it was for another link.
pub(super) fn text_pick_cancel(a: &mut App) -> bool {
    let Some(pick) = pick_done(a) else { return false };
    app_toast_dismiss(a);
    resume(a, pick, None);
    true
}

/// The box left for Link to... typed in again, its caret where it was, or behind the link that came.
fn resume(a: &mut App, pick: TypedPick, link: Option<&str>) {
    let Some((anchor, caret)) = pick.resume else { return };
    let mut b = pick.b;
    if ed_ref(a).open_page().is_none_or(|p| page_text_get(p, b.id).is_none()) {
        b.id = 0; // (nothing was typed in it yet)
    }
    let at = pick.at;
    if !typing_open(a, b, None) {
        return;
    }
    typing_select(a, anchor, caret);
    if let Some(link) = link {
        typing_do(a, |buf| {
            buf.set_caret(at.0, false);
            buf.set_caret(at.1, true);
            buf.replace_selection(link)
        });
    }
}

/// A box of the page changed in a visit of its own: one undo step. Whether it was.
pub(super) fn text_now(a: &mut App, b: TextBox) -> bool {
    text_leave(a);
    let Some(mut v) = text_begin(a) else { return false };
    let ok = text_put(a, &mut v, b);
    text_end(a, v);
    if let Err(why) = ok {
        refused(a, why);
        return false;
    }
    true
}

// ---- a link's card ----

/// The text of box `id`, as it is typed or as the page has it.
fn text_of(a: &App, id: u32) -> Option<String> {
    match typing_box(a) {
        Some((b, buf)) if b.id == id => Some(buf.text().to_string()),
        _ => page_text_get(ed_ref(a).open_page()?, id).map(|b| b.text.clone()),
    }
}

/// Typed link t: what the text says, and where its words are (page px).
fn link_of(a: &App, t: TypedLink) -> Option<(crate::pagetext::TextLink, Vec<Rect>)> {
    let l = text_links(&text_of(a, t.text_box)?).into_iter().nth(t.nth as usize)?;
    let rects = match typing_box(a) {
        Some((b, _)) if b.id == t.text_box => typing_rects(a, l.at.start, l.at.end),
        _ => page_text_layout(ed_ref(a).open_page()?, t.text_box, a.dpi)?.links().into_iter().find(|q| q.nth == t.nth as usize)?.rects,
    };
    Some((l, rects))
}

/// The card of typed link t: where it goes, then Open, Change where it goes... and Remove link.
pub(super) fn text_card(a: &mut App, t: TypedLink) {
    let Some((l, rects)) = link_of(a, t) else { return };
    let title = place_name(a, &l.at.to);
    let page = typed_target(&l.at.to, &ed_ref(a).nb).and_then(|t| ed_ref(a).nb.page_ids.iter().position(|&p| t == format!("p{p}")));
    link_off(a);
    let s = ed_ref(a);
    let (pid, readonly) = (s.open_pid(), s.open_page().is_some_and(|p| p.readonly));
    with_card(a, |c, _a, _nb, _nav| linkcard_set_typed(c, pid, t, &title, page.map_or(-1, |i| i as i32), readonly));
    card_place(a, rects);
}

/// A finger held on (x, y), or the pen with the Text tool: the card of the typed link there. One that links.ini mirrors
/// has the card any link has, but while the Text tool is on. Whether there was one.
pub(super) fn text_card_held(a: &mut App, x: f32, y: f32) -> bool {
    let mut l = NavLink::default();
    let Some((t, _, _)) = text_link_under(a, x, y, false).or_else(|| if link_under(a, x, y, &mut l) { None } else { text_link_under(a, x, y, true) }) else {
        return false;
    };
    if !ed_ref(a).tt.on && text_link_mirror(ed_ref(a), t).is_some() {
        return false;
    }
    text_card(a, t);
    true
}

/// What a tap on typed link t's card asked.
pub(super) fn text_card_result(a: &mut App, t: TypedLink, row: CardRow) {
    let found = link_of(a, t);
    card_close(a);
    let Some((l, rects)) = found else { return };
    let typing = typing_box(a).filter(|(b, _)| b.id == t.text_box).map(|(_, buf)| (buf.anchor(), buf.caret()));
    match row {
        CardRow::Open => {
            text_leave(a);
            text_link_follow(a, &l.at.to, &rects);
        }
        CardRow::Retarget => {
            let Some(text) = text_of(a, t.text_box) else { return };
            let shown = l.at.desc.or(if matches!(l.at.to, LinkTo::Title(_)) { Some(l.at.target) } else { None });
            let words = shown.map_or(String::new(), |(x, y)| text[x..y].replace("\\[", "[").replace("\\]", "]"));
            let Some(b) = typing_box(a).map(|(b, _)| b).filter(|_| typing.is_some()).or_else(|| page_text_get(ed_ref(a).open_page()?, t.text_box)) else { return };
            let pick = TypedPick { b: TextBox { text, ..b.clone() }, at: (l.at.start, l.at.end), words, resume: typing, notes: false };
            let current = typed_target(&l.at.to, &ed_ref(a).nb).unwrap_or_default();
            text_leave(a);
            let area = area_left(a, t.text_box, pick.at, rects.iter().fold(RECT_EMPTY, |u, r| rect_union(u, *r)));
            pick_open(a, pick, area, &current);
        }
        CardRow::Delete => {
            if typing.is_some() {
                typing_do(a, |buf| {
                    let w = l.at.desc.unwrap_or(l.at.target);
                    let words = buf.text()[w.0..w.1].to_string();
                    buf.set_caret(l.at.start, false);
                    buf.set_caret(l.at.end, true);
                    buf.replace_selection(&words)
                });
                return;
            }
            let Some(b) = ed_ref(a).open_page().and_then(|p| page_text_get(p, t.text_box)).cloned() else { return };
            if let Some(text) = text_link_removed(&b.text, t.nth as usize) {
                text_now(a, TextBox { text, ..b });
            }
        }
        _ => {}
    }
}

// ---- task boxes ----

/// The task box drawn under (x, y) of the screen, or a finger's breadth from it: the text box it is in, and the byte its
/// line starts at. None in the box typed in, where a task's marks are as they are typed.
pub(super) fn text_task_under(a: &App, x: f32, y: f32) -> Option<(u32, usize)> {
    let s = ed_ref(a);
    let p = s.open_page().filter(|p| p.text.is_some())?;
    if text_link_under(a, x, y, false).is_some() {
        return None;
    }
    let (mut px, mut py) = (0.0, 0.0);
    to_page(s, x, y, &mut px, &mut py);
    let own = typing_box(a).map(|(b, _)| b.id);
    let grow = |r: Rect| {
        let least = (NAV_LINK_MIN_MM * a.dpi / 25.4 / s.zoom.max(1.0)) as i32;
        rect_inflate(r, ((least - r.w) / 2).max(2))
    };
    let far = |r: Rect| (px - (r.x + r.w / 2) as f32).hypot(py - (r.y + r.h / 2) as f32);
    page_text(p)
        .iter()
        .filter(|b| own != Some(b.id) && b.text.contains('['))
        .filter_map(|b| Some((b.id, page_text_layout(p, b.id, a.dpi)?)))
        .flat_map(|(id, d)| d.tasks().into_iter().map(move |t| (id, t)))
        .filter(|(_, t)| rect_contains(grow(t.rect), px as i32, py as i32))
        .min_by(|a, b| far(a.1.rect).total_cmp(&far(b.1.rect)))
        .map(|(id, t)| (id, t.at))
}

/// The task checked, or not any more: one undo step.
pub(super) fn text_task_tick(a: &mut App, (id, at): (u32, usize)) {
    if refuse_readonly(a) {
        return;
    }
    let Some(b) = ed_ref(a).open_page().and_then(|p| page_text_get(p, id)).cloned() else { return };
    let end = b.text[at..].find('\n').map_or(b.text.len(), |i| at + i);
    let Some((i, mark)) = md_toggle(&b.text[at..end]) else { return };
    let mut text = b.text.clone();
    text.replace_range(at + i..at + i + 1, mark);
    text_now(a, TextBox { text, ..b });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_as_it_is_typed() {
        assert_eq!(address_of(" tides.example/table ").as_deref(), Some("https://tides.example/table"));
        assert_eq!(address_of("http://tides.example").as_deref(), Some("http://tides.example"));
        for bad in ["", "tides", "two words.example", "https://", "ftp://tides.example", "tides."] {
            assert_eq!(address_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_link_is_written_so_that_it_reads_back() {
        let web = LinkTo::Web("https://tides.example/table".into());
        assert_eq!(piece(&web, "https://tides.example/table").as_deref(), Some("https://tides.example/table"));
        assert_eq!(piece(&web, "the table").as_deref(), Some("[the table](https://tides.example/table)"));
        assert_eq!(piece(&LinkTo::Page("nb1".into(), 7), "Tides [high]").as_deref(), Some("[Tides \\[high\\]](grimoire:n:nb1:p7)"));
        assert_eq!(piece(&LinkTo::Node("a-b".into()), "Waves").as_deref(), Some("[Waves](id:a-b)"));
    }

    #[test]
    fn what_was_copied_that_can_be_linked_to() {
        let of = |t: &str| {
            keyboard_clipboard_set(t);
            copied()
        };
        assert_eq!(of("https://tides.example"), Some((LinkTo::Web("https://tides.example".into()), "https://tides.example".into())));
        assert_eq!(of("grimoire:n:nb1:p7"), Some((LinkTo::Page("nb1".into(), 7), String::new())));
        assert_eq!(of("[Tides](grimoire:n:nb1:p7)"), Some((LinkTo::Page("nb1".into(), 7), "Tides".into())));
        assert_eq!(of("id:1234-abc"), Some((LinkTo::Node("1234-abc".into()), String::new())));
        for no in ["", "some words", "words and https://tides.example", "a.b", "two\nhttps://tides.example"] {
            assert_eq!(of(no), None, "{no}");
        }
        keyboard_clipboard_set("");
    }
}
