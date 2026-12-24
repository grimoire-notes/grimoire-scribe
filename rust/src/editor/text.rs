//! Typed text on the open page (issue #405): its boxes changed, drawn, undone and saved, and their links followed. The
//! boxes are pagetext.rs, how they are laid out and drawn pagetextdraw.rs, their links in links.ini pagetextlink.rs;
//! this is what the editor does with them.
//!
//! A change to the page's text is a visit: text_begin, any number of text_put and text_take (each drawn as it is made),
//! text_end, which is one undo step of the page with the boxes as they were and the links they had. Nothing else may
//! change the page while a visit is open (the pen on the page, a page turn, an undo end it first). An autosave in
//! the middle of one writes the text as it is, and its links.

use super::*;
use crate::notelink::{link_target, LinkTo};

/// The page's text as a visit found it, and the page px it has drawn in since.
pub(super) struct TextVisit {
    pid: u32,
    boxes: Vec<TextBox>,
    links: Vec<NavLink>,
    drawn: Rect,
    /// what it drew since `fresh` was last asked
    lately: Rect,
    /// its changes are drawn on the page and shown by who made them (texttool.rs), with the caret
    pub(super) quiet: bool,
}

impl TextVisit {
    /// The page px drawn since this was last asked.
    pub(super) fn fresh(&mut self) -> Rect {
        std::mem::replace(&mut self.lately, RECT_EMPTY)
    }
}

fn typed_of(s: &EditorState, pid: u32) -> Vec<NavLink> {
    s.nav.links.iter().filter(|l| l.pid == pid && l.typed.is_some()).copied().collect()
}

/// A visit to the open page's text begins. None on no page, or one that is read-only (the caller says so:
/// refuse_readonly).
pub(super) fn text_begin(a: &mut App) -> Option<TextVisit> {
    let s = ed(a);
    let p = s.open_page().filter(|p| !p.readonly)?;
    let boxes = page_text(p).to_vec();
    step_begin(s, true);
    Some(TextVisit { pid: s.open_pid(), boxes, links: typed_of(s, s.open_pid()), drawn: RECT_EMPTY, lately: RECT_EMPTY, quiet: false })
}

/// The box typed in, drawn with its markers, or none: what changes of the look is drawn.
pub(super) fn text_editing(a: &mut App, v: &mut TextVisit, editing: Option<(u32, TypedLook)>) {
    let Some(p) = ed(a).open_page() else { return };
    let ids: Vec<u32> = p.text.as_ref().and_then(|t| t.editing()).iter().chain(editing.iter()).map(|e| e.0).collect();
    // (its file says nothing of it: the page is not changed)
    text_changed(a, v, &ids, false, |p, _| {
        page_text_set_editing(p, editing);
        Ok(())
    })
    .ok();
}

/// A box put on the page in a visit (pagetextdraw.rs page_text_set: in place of the one with its id, or a new one for
/// id 0; blank text takes it away), and drawn. Its id.
pub(super) fn text_put(a: &mut App, v: &mut TextVisit, b: TextBox) -> Result<u32, TextRefused> {
    let Some(p) = ed(a).open_page() else { return Err(TextRefused::ReadOnly) };
    let id = if b.id == 0 { page_text_new_id(p) } else { b.id };
    text_changed(a, v, &[id], true, |p, dpi| page_text_set(p, TextBox { id, ..b }, dpi).map(|_| ()))?;
    Ok(id)
}

/// Box `id` taken off the page in a visit. Whether it was there.
pub(super) fn text_take(a: &mut App, v: &mut TextVisit, id: u32) -> bool {
    text_changed(a, v, &[id], true, |p, _| page_text_remove(p, id).map(|_| ()).ok_or(TextRefused::ReadOnly)).is_ok()
}

// f changes the page's boxes `ids`; where they drew and draw now is drawn again and shown.
fn text_changed(a: &mut App, v: &mut TextVisit, ids: &[u32], written: bool, f: impl FnOnce(&mut Page, f32) -> Result<(), TextRefused>) -> Result<(), TextRefused> {
    let dpi = a.dpi;
    let s = ed(a);
    let Some(p) = s.open_page_mut() else { return Err(TextRefused::ReadOnly) };
    let was = page_text_bounds_of(p, ids, dpi);
    f(p, dpi)?;
    let r = rect_union(was, page_text_bounds_of(p, ids, dpi));
    let r = rect_intersect(r, Rect { x: 0, y: 0, w: s.pgw, h: s.pgh });
    if written {
        s.text_stale = true;
        mark_changed(s);
    }
    text_drawn(a, v, r);
    Ok(())
}

// Part r of the page drawn as its boxes are now, in a visit.
fn text_drawn(a: &mut App, v: &mut TextVisit, r: Rect) {
    v.drawn = rect_union(v.drawn, r);
    v.lately = rect_union(v.lately, r);
    if !rect_is_empty(r) {
        // (base keeps the page as the visit found it, for the step's patch: text_end)
        ed(a).base_hold = true;
        draw_page(a, r);
        if !v.quiet {
            show(a, r, RefreshMode::Ui);
        }
    }
}

/// The box typed in (`was`: as it was laid out) shown in another way, another of its links with where it goes: the lines
/// that changed are drawn. Its layout now.
pub(super) fn text_look(a: &mut App, v: &mut TextVisit, id: u32, look: TypedLook, was: &TextBoxLayout) -> Option<Rc<TextBoxLayout>> {
    let dpi = a.dpi;
    let s = ed(a);
    let (w, h) = (s.pgw, s.pgh);
    let p = s.open_page_mut()?;
    page_text_set_editing(p, Some((id, look)));
    let now = page_text_layout(p, id, dpi)?;
    text_drawn(a, v, rect_intersect(page_text_lines_changed(was, &now), Rect { x: 0, y: 0, w, h }));
    Some(now)
}

/// What a key made of the box typed in (shown as `look` says; `was`: as it was laid out before the key): it is put on the page, or taken off it while its text says nothing, and only the lines that changed are drawn. The box and its
/// layout as they are now, or why it was not put there, with the page as it was.
pub(super) fn text_type(a: &mut App, v: &mut TextVisit, b: TextBox, look: TypedLook, was: &TextBoxLayout) -> Result<(TextBox, Rc<TextBoxLayout>), TextRefused> {
    let dpi = a.dpi;
    let s = ed(a);
    let (w, h) = (s.pgw, s.pgh);
    let Some(p) = s.open_page_mut() else { return Err(TextRefused::ReadOnly) };
    let id = if b.id == 0 && !text_is_blank(&b.text) { page_text_new_id(p) } else { b.id };
    let mut b = TextBox { id, ..b };
    page_text_set(p, b.clone(), dpi)?;
    page_text_set_editing(p, Some((id, look)));
    if let Some(on) = page_text_get(p, id) {
        b = on.clone(); // (as tall as its text, and as the page keeps it)
    }
    let now = page_text_layout_typed(p, &b, look, dpi);
    let r = rect_intersect(page_text_lines_changed(was, &now), Rect { x: 0, y: 0, w, h });
    s.text_stale = true;
    mark_changed(s);
    text_drawn(a, v, r);
    Ok((b, now))
}

/// A visit ends: the box typed in is drawn as it is read, the links are made again, and what changed is one undo step.
/// Whether anything did.
pub(super) fn text_end(a: &mut App, mut v: TextVisit) -> bool {
    text_editing(a, &mut v, None);
    let dpi = a.dpi;
    let s = ed(a);
    if s.open_pid() != v.pid || s.open_page().is_none() {
        s.base_hold = false;
        return false;
    }
    page_text_follow_paper(s.open_page_mut().unwrap(), dpi); // (a box typed in was as tall as its text with the markers)
    let edit = text_edit(&v.boxes, page_text(s.open_page().unwrap()));
    text_links_make(s);
    let changed = edit.is_some();
    if let Some(edit) = edit {
        let links = LinkEdit { pid: v.pid, records: link_changes(&v.links, &typed_of(s, v.pid)) };
        if let Some(h) = s.cur_hist() {
            history_push_text(&mut s.hist[h].h, edit, Some(links));
        }
        mark_changed(s);
    }
    step_end(s, v.drawn);
    if changed {
        bar_rebuild(a);
        repaint_panel(a, RefreshMode::Ui);
    }
    changed
}

/// The visit under way ends (EditorState.text_visit), before the page is left, undone, cleared or given another paper.
/// Whether there was one.
pub(super) fn text_leave(a: &mut App) -> bool {
    let typed = text_gone(a);
    let Some(v) = ed(a).text_visit.take() else { return false };
    text_end(a, *v);
    if typed {
        compose_all(a, RefreshMode::Ui); // (the keyboard, the toolbar, and the page where it was)
    }
    true
}

// The records of an undo step from the links before to those after, by seed.
fn link_changes(before: &[NavLink], after: &[NavLink]) -> Vec<(Option<LinkRec>, Option<LinkRec>)> {
    let find = |v: &[NavLink], seed: u32| v.iter().find(|l| l.seed == seed).map(link_rec);
    let mut out = Vec::new();
    for b in before {
        let now = find(after, b.seed);
        if now != Some(link_rec(b)) {
            out.push((Some(link_rec(b)), now));
        }
    }
    out.extend(after.iter().filter(|l| find(before, l.seed).is_none()).map(|l| (None, Some(link_rec(l)))));
    out
}

/// The open page's typed links made again in memory from its text (pagetextlink.rs), when it changed since they were:
/// links.ini is written with the page (text_links_save).
pub(super) fn text_links_make(s: &mut EditorState) {
    if !std::mem::take(&mut s.text_stale) {
        return;
    }
    if let Some(ip) = s.page_ix() {
        text_links_of(s, ip);
    }
}

/// The same for the page of cache entry e.
pub(super) fn text_links_of(s: &mut EditorState, e: usize) {
    let pid = s.hist[e].page_id;
    let Some(p) = s.hist[e].page.as_deref() else { return };
    let made = typed_links_make(&mut s.nav, Some(&s.dl), &s.nb, p, pid, store_dpi());
    if made.changes.is_empty() {
        return;
    }
    if made.left > 0 {
        qlog!("editor: page id %u: %d typed link(s) past links.ini's limits work from the text alone", pid, made.left as i32);
    }
    s.links_migrated(); // (written with the page, else by the idle ticks)
    s.text_links = true;
}

/// The typed links of the page just written, into links.ini: the same save (save_page_for).
pub(super) fn text_links_save(a: &mut App) {
    if std::mem::take(&mut ed(a).text_links) {
        links_flush(a);
    }
}

/// A step just undone or done again put boxes back: their links as the step has them, then made again from the text.
pub(super) fn text_links_undone(s: &mut EditorState, ih: usize, undo: bool) {
    let Some(e) = history_moved_link(&s.hist[ih].h, undo).cloned() else { return };
    for (b, af) in &e.records {
        let want = if undo { b } else { af };
        match want {
            Some(r) if s.nav.links_writable => {
                nav_link_put(&mut s.nav, &rec_link(e.pid, r));
            }
            None => {
                if let Some(r) = b.as_ref().or(af.as_ref()) {
                    nav_link_remove(&mut s.nav, e.pid, r.seed);
                }
            }
            _ => {}
        }
    }
    s.text_links = true;
    s.links_migrated();
}

// ---- the lasso's steps (select.rs) ----

/// The open page's text and its links as a step of the lasso finds them.
pub(super) struct TextWas {
    boxes: Vec<TextBox>,
    links: Vec<NavLink>,
}

pub(super) fn text_was(s: &EditorState) -> TextWas {
    TextWas { boxes: s.open_page().map_or(Vec::new(), |p| page_text(p).to_vec()), links: typed_of(s, s.open_pid()) }
}

/// What the step made of the text, for its undo: the boxes it changed, and their links' records, made again from the text
/// (written with the page: text_links_save).
#[allow(clippy::type_complexity)]
pub(super) fn text_did(s: &mut EditorState, was: &TextWas) -> (Option<TextStep>, Vec<(Option<LinkRec>, Option<LinkRec>)>) {
    let Some(edit) = s.open_page().and_then(|p| text_edit(&was.boxes, page_text(p))) else { return (None, Vec::new()) };
    s.text_stale = true;
    text_links_make(s);
    let now = typed_of(s, s.open_pid());
    (Some(edit), link_changes(&was.links, &now))
}

/// The step was refused: the boxes as they were (the caller draws the page again there).
pub(super) fn text_put_back(s: &mut EditorState, was: TextWas) {
    if let Some(p) = s.open_page_mut().filter(|p| page_text(p) != was.boxes) {
        page_text_replace(p, was.boxes);
    }
}

/// Text lies over all ink: over what the pen just drew in r of the page canvas, it is put back before that is shown.
pub(super) fn text_over(s: &mut EditorState, r: Rect, dpi: f32) {
    let Some(ip) = s.page_ix() else { return };
    let Some(p) = s.hist[ip].page.as_deref().filter(|p| p.text.is_some()) else { return };
    if !rect_is_empty(r) {
        page_text_render(&mut s.page_canvas, p, r, dpi, None);
    }
}

/// The page's last n strokes, drawn just now over its text: where they and the text meet, the ink was laid on the
/// letters' gray edges rather than on the page, so those tiles are drawn again as a fresh page is. What was drawn.
/// (base keeps the page before the step, as sym_redraw_overlaps leaves it.)
pub(super) fn text_redraw_under(a: &mut App, n: usize) -> Option<Rect> {
    let dpi = a.dpi;
    let s = ed(a);
    let p = s.open_page().filter(|p| p.text.is_some())?;
    let last = &p.strokes[p.strokes.len().saturating_sub(n)..];
    let ids: Vec<u32> = page_text(p).iter().map(|b| b.id).collect();
    let boxes: Vec<Rect> = ids.iter().map(|&id| page_text_bounds_of(p, &[id], dpi)).collect();
    let met: Vec<&Box<Stroke>> = last.iter().filter(|x| boxes.iter().any(|&b| rect_overlaps(b, rect_inflate(x.bbox, 2)))).collect();
    if met.is_empty() {
        return None;
    }
    let mut m = tile_mask_new(s.page_canvas.w, s.page_canvas.h)?;
    for x in met {
        stroke_mark_tiles(&mut m, x, dpi);
    }
    tile_mask_seal(&mut m);
    let (at, m) = (tile_mask_bounds(&m), Rc::new(m));
    let hold = std::mem::replace(&mut s.base_hold, true);
    let mut drawn = RECT_EMPTY;
    for b in boxes {
        let r = rect_intersect(b, at);
        if !rect_is_empty(r) {
            draw_page_in(a, r, Some(m.clone()));
            drawn = rect_union(drawn, r);
        }
    }
    ed(a).base_hold = hold;
    (!rect_is_empty(drawn)).then_some(drawn)
}

/// Whether what the step under way drew in r left the page as it was: an eraser over text alone, which takes nothing.
pub(super) fn text_unmarked(s: &EditorState, r: Rect) -> bool {
    s.open_page().is_some_and(|p| p.text.is_some()) && base_valid(s) && patch_capture(&s.base, &s.page_canvas, r).is_none()
}

// ---- links ----

/// Every link of `seeds` on the open page sent to `target`, or (None) taken away: one drawn by hand in links.ini, one
/// typed in the text, whose words stay. Saved, and one undo step. False, with everything as it was, when it could not
/// be saved.
pub(super) fn links_change(a: &mut App, pid: u32, seeds: &[u32], target: Option<&str>) -> bool {
    text_leave(a);
    let dpi = a.dpi;
    let s = ed(a);
    let links: Vec<NavLink> = seeds.iter().filter_map(|&k| nav_link_get(&s.nav, pid, k)).collect();
    // (these, and every typed one: the numbers of those after one taken away change)
    let mine = |s: &EditorState| s.nav.links.iter().filter(|l| l.pid == pid && (l.typed.is_some() || seeds.contains(&l.seed))).copied().collect::<Vec<_>>();
    if links.iter().any(|l| l.typed.is_some()) && !s.open_page().is_some_and(|p| !p.readonly) {
        return false;
    }
    let before = mine(s);
    let boxes = s.open_page().map_or(Vec::new(), |p| page_text(p).to_vec());
    let mut ok = true;
    s.boxes.stale = true;
    for l in links.iter().filter(|l| l.typed.is_none()) {
        match target {
            Some(t) => ok &= nav_link_set(&mut s.nav, pid, l.seed, t) == 0, // (its area stays)
            None => nav_link_remove(&mut s.nav, pid, l.seed),
        }
    }
    // (the last in a box first: taking one away moves the numbers of those after it)
    let mut typed: Vec<TypedLink> = links.iter().filter_map(|l| l.typed).collect();
    typed.sort_by_key(|t| std::cmp::Reverse((t.text_box, t.nth)));
    let mut drawn = RECT_EMPTY;
    if !typed.is_empty() {
        let nb = s.nb.id;
        let to = target.map(|t| typed_to(t, nb.as_str()));
        let Some(p) = s.open_page_mut() else { return false };
        let ids: Vec<u32> = typed.iter().map(|t| t.text_box).collect();
        drawn = page_text_bounds_of(p, &ids, dpi);
        for t in typed {
            let Some(b) = page_text_get(p, t.text_box).cloned() else { continue };
            let text = match &to {
                Some(to) => to.as_ref().and_then(|to| text_link_sent(&b.text, t.nth as usize, to)),
                None => text_link_removed(&b.text, t.nth as usize),
            };
            ok &= text.is_some_and(|text| page_text_set(p, TextBox { text, ..b }, dpi).is_ok());
        }
        drawn = rect_union(drawn, page_text_bounds_of(p, &ids, dpi));
        s.text_stale = true;
        text_links_make(s);
    }
    let edit = s.open_page().and_then(|p| text_edit(&boxes, page_text(p)));
    if edit.is_some() {
        step_begin(s, true);
        mark_changed(s);
        ok = ok && save_page(a);
    }
    let s = ed(a);
    if !ok || nav_save_links(s.nb.id.as_str(), &mut s.nav, &s.nb) != 0 {
        if let (Some(_), Some(p)) = (&edit, s.open_page_mut()) {
            page_text_replace(p, boxes);
            mark_changed(s);
        }
        s.base_hold = false;
        nav_load(s.nb.id.as_str(), &mut s.nav);
        migration_reset(s);
        return false;
    }
    s.links_dirty = false; // (the save wrote every migrated area too)
    s.changed = true;
    let links = LinkEdit { pid, records: link_changes(&before, &mine(s)) };
    let h = s.cur_hist();
    match (h, edit) {
        (Some(h), Some(edit)) => {
            history_push_text(&mut s.hist[h].h, edit, Some(links));
            draw_page(a, rect_intersect(drawn, Rect { x: 0, y: 0, w: ed_ref(a).pgw, h: ed_ref(a).pgh }));
            step_end(ed(a), drawn);
            show(a, drawn, RefreshMode::Ui);
        }
        (Some(h), None) => history_push_link(&mut s.hist[h].h, links),
        (None, _) => s.base_hold = false,
    }
    true
}

/// The typed link under (x, y) on screen, on the open page: by its words alone, or (`near`) grown to a finger's size.
pub(super) fn text_link_under(a: &App, x: f32, y: f32, near: bool) -> Option<(TypedLink, LinkTo, Vec<Rect>)> {
    let s = ed_ref(a);
    let p = s.open_page().filter(|p| p.text.is_some())?;
    let (mut px, mut py) = (0.0, 0.0);
    to_page(s, x, y, &mut px, &mut py);
    page_text_link_at(p, px, py, if near { NAV_LINK_MIN_MM * a.dpi / 25.4 } else { 0.0 }, a.dpi)
}

/// The link of links.ini that mirrors typed link t of the open page.
pub(super) fn text_link_mirror(s: &EditorState, t: TypedLink) -> Option<NavLink> {
    let pid = s.open_pid();
    s.nav.links.iter().find(|l| l.pid == pid && l.typed == Some(t)).copied()
}

/// A finger's tap on a typed link followed from the text: to a page or a note as a link drawn there, a title or a file
/// of the notes folder as in a text note, a web address on its card (its code for a phone's camera).
pub(super) fn text_link_follow(a: &mut App, to: &LinkTo, rects: &[Rect]) {
    if let Some(t) = typed_target(to, &ed_ref(a).nb) {
        follow_target(a, &t);
        return;
    }
    match to {
        LinkTo::Web(u) => {
            if weblinks_address_ok(u.as_bytes()) {
                card_show_address(a, 0, u, rects.to_vec());
            } else if !u.to_ascii_lowercase().starts_with("mailto:") {
                app_toast(a, tr("Couldn't open that note."), 3000);
            } else if !(sys_opens_links() && sys_open_link(u)) {
                app_toast(a, tr("Web links open on your computer."), 3000);
            }
        }
        LinkTo::File(path, search) => {
            // (a page is in no folder of the notes: a path is read from the notes folder itself)
            match crate::roam::roam_resolve_rel("", path) {
                Some(r) if crate::roam::roam_there(&r) => {
                    open_node(a, &search.as_ref().map_or_else(|| format!("file:{r}"), |k| format!("file:{r}::{k}")));
                }
                _ => app_toast(a, tr("Couldn't open that note."), 3000),
            }
        }
        LinkTo::Page(..) => app_toast(a, tr("Notebook or page no longer exists."), 3000),
        LinkTo::Node(_) | LinkTo::Title(_) => {
            open_node(a, &link_target(to));
        }
    }
}

// ---- for the scenario runner ----

/// A script's `pagetext` line: a box of typed text put on the open page, changed or taken away, as one visit of a
/// person typing would be (one undo step), before there is anything to type with and after. False for a line that does
/// not read or could not be done.
///
///   new X Y [k=v ...] :: TEXT    a box started where a tap at (X, Y), page mm, would start one (page_text_new_box)
///   box X Y W [k=v ...] :: TEXT  a box at (X, Y), W wide, page mm
///   set ID [k=v ...] [:: TEXT]   the box with that id, changed
///   take ID                      the box taken away
///   edit ID [LINE]               the box drawn as while it is typed in, from its line LINE, the caret in no link;
///                                until `edit off`
///   draft ID :: TEXT             the text of the box `edit` left open, as typing would change it
///
/// k is size, h (mm), face (its id), align (left, center, right), rules (0 or 1), x, y, w; `\n` in TEXT is a line's
/// end. Boxes are numbered from 1 on a page that had none.
pub fn editor_text_script(a: &mut App, line: &str) -> bool {
    if a.scr != ScreenId::Editor || !ed_ref(a).open || refuse_readonly(a) {
        return false;
    }
    let (head, text) = match line.split_once("::") {
        Some((h, t)) => (h, Some(t.strip_prefix(' ').unwrap_or(t).replace("\\n", "\n"))),
        None => (line, None),
    };
    let mut words = head.split_whitespace();
    let verb = words.next().unwrap_or("");
    let rest: Vec<&str> = words.collect();
    let px = a.dpi / 25.4;
    let t16 = |v: &str| v.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| (v * px * T16 as f32).round() as i32);
    if verb == "edit" && rest == ["off"] {
        return text_leave(a);
    }
    if verb != "edit" && verb != "draft" {
        text_leave(a);
    }
    if verb == "edit" {
        let Some(id) = rest.first().and_then(|w| w.parse::<u32>().ok()) else { return false };
        let first = rest.get(1).and_then(|w| w.parse().ok()).unwrap_or(0);
        let Some(mut v) = ed(a).text_visit.take().map(|v| *v).or_else(|| text_begin(a)) else { return false };
        text_editing(a, &mut v, Some((id, TypedLook { first, open: None })));
        ed(a).text_visit = Some(Box::new(v));
        return ed_ref(a).open_page().is_some_and(page_text_editing);
    }
    let n = match verb {
        "new" => 2,
        "box" => 3,
        "set" | "take" | "draft" => 1,
        _ => return false,
    };
    if rest.len() < n {
        return false;
    }
    let Some(p) = ed_ref(a).open_page() else { return false };
    let mut b = match verb {
        "new" => match (t16(rest[0]), t16(rest[1])) {
            (Some(x), Some(y)) => page_text_new_box(p, x / T16, y / T16, a.dpi),
            _ => return false,
        },
        "box" => match (t16(rest[0]), t16(rest[1]), t16(rest[2])) {
            (Some(x), Some(y), Some(w)) => TextBox { x, y, w, ..Default::default() },
            _ => return false,
        },
        _ => match rest[0].parse().ok().and_then(|id| page_text_get(p, id)) {
            Some(b) => b.clone(),
            None => return false,
        },
    };
    for w in &rest[n..] {
        let Some((k, v)) = w.split_once('=') else { return false };
        let on = |b: &mut TextBox, bit: u8, on: bool| b.flags = if on { b.flags | bit } else { b.flags & !bit };
        match (k, t16(v)) {
            ("size", Some(v)) => b.size = v.max(1) as u32,
            ("x", Some(v)) => b.x = v,
            ("y", Some(v)) => b.y = v,
            ("w", Some(v)) => b.w = v,
            ("h", Some(v)) => {
                b.h = v;
                on(&mut b, TEXT_FIXED_H, true);
            }
            ("rules", _) => on(&mut b, TEXT_ON_RULES, v == "1"),
            ("face", _) => match TEXT_FACES.iter().position(|f| *f == v) {
                Some(f) => b.face = f as u16,
                None => return false,
            },
            ("align", _) => match ["left", "center", "right"].iter().position(|f| *f == v) {
                Some(f) => b.align = f as u8,
                None => return false,
            },
            _ => return false,
        }
    }
    if let Some(text) = text {
        b.text = text;
    }
    let id = b.id;
    if verb == "draft" {
        let Some(mut v) = ed(a).text_visit.take() else { return false };
        let ok = text_put(a, &mut v, b).is_ok();
        ed(a).text_visit = Some(v);
        return ok;
    }
    let Some(mut v) = text_begin(a) else { return false };
    let ok = if verb == "take" { text_take(a, &mut v, id) } else { text_put(a, &mut v, b).is_ok() };
    text_end(a, v);
    ok
}

/// What a script asks of the page's text (`editor.pagetext.KEY`): boxes (their ids), box.ID (x,y,w,h in page px, the em,
/// the face, how its lines lie, its flags, region and cell), text.ID, lines.ID (each line shown as it reads, " | "
/// between), baselines.ID, more.ID (1: it goes on past its end), height.ID, links (the text's links, and of them those
/// links.ini has: "3/2"), tasks.ID, ini (the `text.` lines of links.ini as written).
pub(super) fn text_probe(a: &App, key: &str) -> Option<String> {
    let s = ed_ref(a);
    let p = s.open_page()?;
    let list = |v: Vec<String>, by: &str| v.join(by);
    if key == "boxes" {
        return Some(list(page_text(p).iter().map(|b| b.id.to_string()).collect(), ","));
    }
    if key == "links" {
        let all: usize = page_text(p).iter().map(|b| text_links(&b.text).len()).sum();
        return Some(format!("{all}/{}", typed_of(s, s.open_pid()).len()));
    }
    if key == "ini" {
        let mut dir = String::new();
        store_notebook_dir(s.nb.id.as_str(), &mut dir, 700);
        let text = std::fs::read_to_string(format!("{dir}/links.ini")).unwrap_or_default();
        return Some(list(text.lines().filter(|l| l.starts_with("text.")).map(str::to_string).collect(), " "));
    }
    let (what, id) = key.split_once('.')?;
    let id: u32 = id.parse().ok()?;
    let b = page_text_get(p, id)?;
    let l = page_text_layout(p, id, a.dpi)?;
    Some(match what {
        "box" => {
            let r = b.rect();
            let (face, align) = (TEXT_FACES.get(b.face as usize).unwrap_or(&"?"), ["left", "center", "right"][b.align.min(2) as usize]);
            format!("{},{},{},{} {:.1} {face} {align} {} {}.{}", r.x, r.y, r.w, r.h, b.em(), b.flags, b.region, b.cell)
        }
        "text" => b.text.replace('\n', "\\n"),
        "lines" => list(l.lines().iter().map(|n| b.text[n.start..n.end].trim_end().to_string()).collect(), " | "),
        "baselines" => list(l.lines().iter().map(|n| n.baseline.to_string()).collect(), ","),
        "more" => (l.more() as i32).to_string(),
        "height" => l.height().to_string(),
        "tasks" => list(l.tasks().iter().map(|t| if t.done { "x" } else { "-" }.to_string()).collect(), ""),
        _ => return None,
    })
}

/// Where a script's `tap panel text.ID.link.N` (the middle of the first line of a box's Nth link), `text.ID.task.N` and
/// `text.ID.line.N` tap: screen pixels.
pub(super) fn text_point(a: &App, name: &str) -> Option<(f32, f32)> {
    let p = ed_ref(a).open_page()?;
    let mut it = name.split('.');
    let id: u32 = it.next()?.parse().ok()?;
    let what = it.next()?;
    let n: usize = it.next()?.parse().ok()?;
    let l = page_text_layout(p, id, a.dpi)?;
    let r = match what {
        "link" => *l.links().iter().find(|k| k.nth == n)?.rects.first()?,
        "task" => l.tasks().get(n)?.rect,
        "line" => {
            let t = l.lines().get(n)?;
            Rect { x: t.x0, y: t.top, w: t.x1 - t.x0, h: t.bottom - t.top }
        }
        _ => return None,
    };
    let r = page_to_screen(a, r);
    Some(((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32))
}
