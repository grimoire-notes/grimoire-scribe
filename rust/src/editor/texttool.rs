//! The Text tool (issue #405): a tap on the page starts a box of typed text there, a tap in one puts the caret at the
//! tapped letter, and the on-screen keyboard or a paired one types. What a key does to the text is textkeys.rs, as in a
//! text note; how a box is laid out and drawn is pagetextdraw.rs; its changes go to the page as one visit
//! (editor/text.rs), one undo step however much was typed. While the box is open its own undo goes back a word at a
//! time.
//!
//! The tool is a mode over the pens, as Select mode is: it is on until a pen, the eraser or Select mode is picked. While
//! a box is typed in, the toolbar makes room for the keyboard, and the page is moved up where the keyboard would cover
//! the caret; it is where it was when the box is left. The caret, the selection and the box's outline are drawn over the
//! screen (text_draw), never on the page.
//!
//! A typed letter is one fast refresh of the lines it changed (page_text_lines_changed); a pause cleans them once.

use super::*;
use crate::notemd::{md_lines_key, Carry, LineKind};
use crate::textedit::{History, TextBuf};
use crate::textkeys::{edit_act, edit_key_of, edit_record, lines_key_of, Dialect, Did, EditKey, EditParts};
use crate::textseen::{empty_link_act, link_open, links_kept_whole, seen_act, LinkSpan};
use std::time::Instant;

/// A pause in typing this long cleans what the fast refreshes left (textview.rs's).
const SETTLE_MS: u32 = 900;
/// A pen drawn at least this far across the paper draws a box's width.
const DRAW_MIN_MM: f32 = 10.0;
/// Lines Page Up and Page Down go by.
const PAGE_LINES: usize = 10;
/// The actions that leave the box open: they change what is seen of it, not what is on the page.
const VIEW_ACTIONS: [i32; 24] = [
    SHORTCUT_ZOOM_OUT,
    SHORTCUT_ZOOM_IN,
    SHORTCUT_SCROLL_UP,
    SHORTCUT_SCROLL_DOWN,
    SHORTCUT_PAN_LEFT,
    SHORTCUT_PAN_RIGHT,
    SHORTCUT_PAN_UP,
    SHORTCUT_PAN_DOWN,
    SHORTCUT_PEN_PAN,
    SHORTCUT_PEN_ZOOM,
    SHORTCUT_FIT_PAGE,
    SHORTCUT_LANDSCAPE_FIT,
    SHORTCUT_INVERT,
    SHORTCUT_LIGHT_DOWN,
    SHORTCUT_LIGHT_UP,
    SHORTCUT_WARMTH_DOWN,
    SHORTCUT_WARMTH_UP,
    SHORTCUT_ROTATION_LOCK,
    SHORTCUT_PINCH_ZOOM,
    SHORTCUT_THEME,
    SHORTCUT_LINK_AREAS,
    SHORTCUT_STATUS,
    SHORTCUT_STATUS_CORNER,
    SHORTCUT_SLEEP,
];

/// The box typed in.
struct Typing {
    /// as it is on the page; id 0 until something is typed in it (it is on no page then)
    b: TextBox,
    buf: TextBuf,
    hist: History,
    /// the first line shown, and the link that shows where it goes
    look: TypedLook,
    lay: Rc<TextBoxLayout>,
}

/// What is drawn over the page for the box typed in, screen px.
#[derive(Clone, Debug, Default, PartialEq)]
struct Overlay {
    caret: Rect,
    selected: Vec<Rect>,
    outline: Rect,
}

/// A key of a paired keyboard held down: again at `at`.
#[derive(Clone, Copy)]
struct Hold {
    code: i32,
    key: EditKey,
    at: u32,
}

/// What a contact of the tool's (Owner::Text) began on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Part {
    #[default]
    None,
    /// the keyboard
    Keys,
    /// the bar at the top (textbar.rs)
    Bar,
    /// the box typed in: the text from where the pen came down is selected as it moves
    Words,
    /// the page: a tap there, or a box's width drawn
    Page,
    /// the frame of a box, its handles and its buttons (textframe.rs)
    Frame,
}

/// The Text tool (EditorState.tt).
#[derive(Default)]
pub(super) struct TextTool {
    pub(super) on: bool,
    typing: Option<Box<Typing>>,
    /// the frame of a box that is not typed in, up (textframe.rs)
    pub(super) frame: Option<Frame>,
    pub(super) kb: Keyboard,
    /// the bar at the top, while a box is typed in (textbar.rs)
    pub(super) bar: TextBar,
    /// the last box was typed in with a paired keyboard: the next one opens without the one on the screen
    paired: bool,
    /// the paired keyboard is read although Shortcuts is off: given back as the box is left
    keys_forced: bool,
    /// a size, a face or a side was chosen: settings.ini has it once the box is left
    chosen: bool,
    hold: Option<Hold>,
    part: Part,
    pub(super) press: Press,
    down_at: u32,
    /// it was asked what is held under it
    held: bool,
    /// the box's width being drawn: its outline, screen px
    drawn: Rect,
    /// the view as the box was opened, and as it was last moved for the caret (zoom, ox, oy)
    view_was: Option<(f32, f32, f32)>,
    view_set: (f32, f32, f32),
    /// where the toolbar goes back to
    pub(super) panel: Rect,
    /// the screen's parts to clean at the next pause (the page's and the bar's), and when
    settle: Rect,
    settle_bar: Rect,
    settle_at: u32,
    /// what the last key took until its refresh was handed over (us), and the area of that refresh: the runner's
    took: (u64, Rect),
}

impl Typing {
    /// The link the caret is in, which shows where it goes.
    fn open_now(&self) -> Option<usize> {
        link_open(&text_link_spans(self.buf.text()), self.buf.sel())
    }
}

impl TextTool {
    /// A box is typed in.
    pub(super) fn typing(&self) -> bool {
        self.typing.is_some()
    }
}

/// The box typed in as it is on the page, and its text with the caret.
pub(super) fn typing_box(a: &App) -> Option<(&TextBox, &TextBuf)> {
    typing_ref(a).map(|e| (&e.b, &e.buf))
}

/// How the next box starts: as the last one was set.
fn next_style(a: &App) -> TextStyle {
    let (s, d) = (&a.settings, TextStyle::default());
    TextStyle { size_hmm: if s.text_size > 0 { s.text_size } else { d.size_hmm }, face: s.text_face as u16, align: s.text_align as u8 }
}

fn typing_ref(a: &App) -> Option<&Typing> {
    ed_ref(a).tt.typing.as_deref()
}

/// Something is in front of the box typed in (a sheet, Link to..., a card): keys and contacts are its.
fn covered(s: &EditorState) -> bool {
    sheet_open(s) || s.lm.state != LmState::Off
}

// ---- the tool ----

/// The Text tool picked, or let go as it is picked again.
pub(super) fn text_toggle(a: &mut App) {
    if ed_ref(a).tt.on {
        text_off(a);
        return;
    }
    sel_off(a);
    ed(a).tt.on = true;
    repaint_panel(a, RefreshMode::Ui);
}

/// The Text tool let go (a pen, the eraser or Select mode picked): the box typed in is left.
pub(super) fn text_off(a: &mut App) {
    if !std::mem::take(&mut ed(a).tt.on) {
        return;
    }
    text_leave(a);
    repaint_panel(a, RefreshMode::Ui);
}

// ---- a box opened and left ----

/// Box `b` typed in from now on: one of the page's, or (id 0) one that is on the page once something is typed. The
/// caret goes to the letter at `at` (page px), or to the text's end. False on a page that takes no text (it is said).
pub(super) fn typing_open(a: &mut App, b: TextBox, at: Option<(i32, i32)>) -> bool {
    text_leave(a);
    if refuse_readonly(a) {
        return false;
    }
    settle_now(a);
    let dpi = a.dpi;
    let Some(mut v) = text_begin(a) else { return false };
    v.quiet = true; // (what it draws is shown here, with the caret)
    let Some(p) = ed_ref(a).open_page() else { return false };
    // (the letter tapped is looked for as the box was drawn, without its marks)
    let seen = if b.id != 0 { page_text_layout_plain(p, b.id, dpi) } else { None };
    let mut buf = TextBuf::new(&b.text);
    buf.set_journal(true);
    let (off, at_end) = match (&seen, at) {
        (Some(l), Some((x, y))) => l.offset_at(x, y),
        _ => (buf.len(), false),
    };
    buf.set_caret_at(off, at_end, false);
    let links = text_link_spans(buf.text());
    links_kept_whole(&mut buf, &links, None, None);
    let look = TypedLook { first: 0, open: link_open(&links, buf.sel()) };
    if b.id != 0 {
        text_editing(a, &mut v, Some((b.id, look)));
    }
    let Some(p) = ed_ref(a).open_page() else { return false };
    let lay = page_text_layout_typed(p, &b, look, dpi);
    let mut e = Box::new(Typing { b, buf, hist: History::default(), look, lay });
    typing_scroll(a, &mut v, &mut e);
    v.fresh();
    let s = ed(a);
    s.text_visit = Some(Box::new(v));
    s.tt.typing = Some(e);
    s.tt.view_was = None;
    settled(&mut s.tt);
    text_panel(s);
    bar_layout(a);
    if !app_shortcuts_on(a) && !ed_ref(a).tt.keys_forced {
        // (a paired keyboard is read while a box is typed in, Shortcuts on or off: as in a text note)
        input_shortcuts_enable(true);
        ed(a).tt.keys_forced = true;
    }
    if !(ed_ref(a).tt.paired && keyboard_paired()) {
        keys_up(a);
    }
    typing_view(a);
    compose_all(a, RefreshMode::Ui);
    touch_context(a);
    true
}

/// A device that types is connected (a controller is not; a page turner counts, so the on-screen keyboard only stays
/// away once a letter has come from it).
fn keyboard_paired() -> bool {
    let mut h: [InputHid; 8] = std::array::from_fn(|_| InputHid::default());
    let n = input_hids(&mut h).clamp(0, 8) as usize;
    h[..n].iter().any(|h| !h.gamepad)
}

/// The on-screen keyboard for the box typed in.
fn keys_up(a: &mut App) {
    let screen = Rect { x: 0, y: 0, w: a.w, h: a.h };
    let kb = &mut ed(a).tt.kb;
    if !kb.open {
        keyboard_open_live(kb);
        kb.area = keyboard_area(kb, screen);
    }
}

/// The link the caret is in or just behind, or that holds the selection.
pub(super) fn typing_link(a: &App) -> Option<TextLink> {
    let e = typing_ref(a)?;
    let (from, to) = e.buf.selection();
    text_links(e.buf.text()).into_iter().find(|l| l.at.start <= from && to <= l.at.end && (from < to || (l.at.start < from && from <= l.at.end)))
}

/// The keyboard asked for with the bar's button, or put away with it.
pub(super) fn keys_asked(a: &mut App, up: bool) {
    if up {
        ed(a).tt.paired = false;
    }
    keys_toggle(a, up);
}

/// The keyboard put away or brought back while the box stays open: the page goes where the caret then shows.
fn keys_toggle(a: &mut App, up: bool) {
    if up {
        keys_up(a);
    } else {
        keyboard_close(&mut ed(a).tt.kb);
        view_back(a);
    }
    typing_view(a);
    compose_all(a, RefreshMode::Ui);
    touch_context(a);
}

/// A tap in the box typed in: the keyboard put away comes back (not while a paired one types).
fn keys_back(a: &mut App) {
    if ed_ref(a).tt.typing() && !ed_ref(a).tt.kb.open && !(ed_ref(a).tt.paired && keyboard_paired()) {
        keys_toggle(a, true);
    }
}

/// The box is typed in no more, before its visit ends (editor/text.rs text_leave): the keyboard is gone, the toolbar
/// and the page are back where they were. Whether one was; the screen is the caller's to draw.
pub(super) fn text_gone(a: &mut App) -> bool {
    let framed = frame_gone(ed(a));
    let s = ed(a);
    if s.tt.typing.take().is_none() {
        return framed;
    }
    s.tt.hold = None;
    s.tt.part = Part::None;
    s.tt.drawn = RECT_EMPTY;
    s.tt.bar = TextBar::default();
    settled(&mut s.tt);
    keyboard_close(&mut s.tt.kb);
    s.panel = std::mem::replace(&mut s.tt.panel, RECT_EMPTY);
    if s.owner == Owner::Text {
        s.owner = Owner::None;
    }
    if std::mem::take(&mut s.tt.keys_forced) {
        let on = app_shortcuts_on(a);
        input_shortcuts_enable(on);
    }
    if std::mem::take(&mut ed(a).tt.chosen) {
        settings_save(&a.settings);
    }
    view_back(a);
    true
}

/// The toolbar is out of the way while a box is typed in or has its frame, and stays so when the screen is laid out again.
pub(super) fn text_panel(s: &mut EditorState) {
    if (s.tt.typing.is_some() || s.tt.frame.is_some()) && !rect_is_empty(s.panel) {
        s.tt.panel = std::mem::replace(&mut s.panel, RECT_EMPTY);
    }
}

// ---- the view ----

/// How far past its ends the page may be moved while a box is typed in, screen px: 0 at any other time.
pub(super) fn text_view_room(a: &App) -> f32 {
    if ed_ref(a).tt.typing.is_some() { a.h as f32 * 0.7 } else { 0.0 }
}

/// Nothing waits for the clean.
fn settled(tt: &mut TextTool) {
    (tt.settle, tt.settle_bar, tt.settle_at) = (RECT_EMPTY, RECT_EMPTY, 0);
}

/// The rows of the screen a box can be typed in: under the bar, over the keyboard.
fn typing_rows(a: &App) -> (i32, i32) {
    let s = ed_ref(a);
    let foot = if s.tt.kb.open { s.tt.kb.area.y } else { a.h };
    ((s.tt.bar.rect.y + s.tt.bar.rect.h).max(status_reserved(a)), foot)
}

/// Moves the page so that the caret is in sight, over the keyboard, with room for a few lines more. Whether it moved.
fn typing_view(a: &mut App) -> bool {
    let (top, foot) = typing_rows(a);
    let Some(c) = caret_at(a) else { return false };
    let pad = ui_px(24.0);
    let room = (3 * c.h).min((foot - top) / 3);
    let (x, up, down) = (c.x, c.y - pad, c.y + c.h + pad);
    let dy = if down > foot {
        down - foot + room
    } else if up < top {
        up - top - room
    } else {
        0
    };
    let dx = if x + pad > a.w {
        x + pad - a.w + a.w / 4
    } else if x - pad < 0 && ed_ref(a).ox > 0.0 {
        x - pad - a.w / 4
    } else {
        0
    };
    if dx == 0 && dy == 0 {
        return false;
    }
    let s = ed(a);
    let was = (s.zoom, s.ox, s.oy);
    s.ox += dx as f32 / s.zoom;
    s.oy += dy as f32 / s.zoom;
    view_clamp(a);
    let s = ed(a);
    if !view_moved(s, was) {
        return false;
    }
    s.tt.view_was.get_or_insert(was);
    s.tt.view_set = (s.zoom, s.ox, s.oy);
    settled(&mut s.tt); // (the whole screen is drawn in grays)
    true
}

/// The page back where it was before it was moved for the caret, unless it was moved by hand since.
fn view_back(a: &mut App) {
    let s = ed(a);
    if let Some(was) = s.tt.view_was.take() {
        if (s.zoom, s.ox, s.oy) == s.tt.view_set {
            (s.zoom, s.ox, s.oy) = was;
        }
    }
    view_clamp(a);
}

/// The screen was turned or laid out again (view_reset): the page moved for the caret on this one.
pub(super) fn text_view_reset(a: &mut App) {
    if ed_ref(a).tt.typing.is_none() {
        return;
    }
    let screen = Rect { x: 0, y: 0, w: a.w, h: a.h };
    let s = ed(a);
    s.tt.view_was = None;
    if s.tt.kb.open {
        s.tt.kb.area = keyboard_area(&s.tt.kb, screen);
    }
    bar_layout(a);
    typing_view(a);
}

// ---- what a key does ----

/// The lines shown go on to the caret's (a text longer than its box), and back once what is left of the text fits.
fn typing_scroll(a: &mut App, v: &mut TextVisit, e: &mut Typing) {
    let dpi = a.dpi;
    let Some(p) = ed_ref(a).open_page() else { return };
    let g = e.lay.wrapped().0.line_of(e.buf.caret(), e.buf.at_end);
    let mut lay = e.lay.clone();
    let mut first = lay.first();
    while g < first || g >= first + lay.lines().len() {
        let next = if g < first { g } else { (first + 1).max((g + 1).saturating_sub(lay.lines().len())).min(g) };
        if next == first {
            break; // (a box lower than the caret's line)
        }
        first = next;
        lay = page_text_layout_typed(p, &e.b, TypedLook { first, ..e.look }, dpi);
    }
    while first > 0 && !lay.more() {
        let back = page_text_layout_typed(p, &e.b, TypedLook { first: first - 1, ..e.look }, dpi);
        if back.more() {
            break;
        }
        (first, lay) = (first - 1, back);
    }
    if first != e.look.first {
        e.look.first = first;
        text_editing(a, v, Some((e.b.id, e.look)));
        e.lay = lay;
    }
}

/// f does something to the text typed in, a key's work or a button's; what it changed is on the page and one step of the
/// text's own undo, of `key`'s kind. What was drawn of the page. A change the page has no room for is not made, and it
/// is said.
fn typing_step(a: &mut App, key: EditKey, t: u32, f: impl FnOnce(&mut Typing) -> Did) -> (Did, Rect) {
    let Some(mut e) = ed(a).tt.typing.take() else { return (Did::Nothing, RECT_EMPTY) };
    let Some(mut v) = ed(a).text_visit.take() else {
        ed(a).tt.typing = Some(e);
        return (Did::Nothing, RECT_EMPTY);
    };
    let (before, was) = (e.buf.sel(), e.buf.clone());
    let mut did = f(&mut e);
    if matches!(did, Did::Edited | Did::Undone) {
        let b = TextBox { text: e.buf.text().to_string(), ..e.b.clone() };
        let look = TypedLook { open: e.open_now(), ..e.look };
        match text_type(a, &mut v, b, look, &e.lay) {
            Ok((b, lay)) => {
                e.look = look;
                if b.text != e.buf.text() {
                    // (a line break of another kind was pasted, which the page keeps as its own)
                    let at = e.buf.caret().min(b.text.len());
                    e.buf = TextBuf::new(&b.text);
                    e.buf.set_journal(true);
                    e.buf.set_caret(at, false);
                    e.hist = History::default();
                }
                (e.b, e.lay) = (b, lay);
            }
            Err(why) => {
                if did == Did::Undone {
                    // (never so in truth: what undo brings back was on the page)
                    let _ = if key == EditKey::Undo { e.hist.redo(&mut e.buf) } else { e.hist.undo(&mut e.buf) };
                }
                e.buf = was;
                did = Did::Nothing;
                refused(a, why);
            }
        }
    }
    edit_record(&mut e.buf, &mut e.hist, before, key, did, t);
    if did == Did::Moved && e.open_now() != e.look.open {
        // (the caret came into a link, or left one)
        let look = TypedLook { open: e.open_now(), ..e.look };
        if let Some(lay) = text_look(a, &mut v, e.b.id, look, &e.lay) {
            (e.look, e.lay) = (look, lay);
        }
    }
    if did != Did::Nothing {
        typing_scroll(a, &mut v, &mut e);
    }
    let drawn = v.fresh();
    let s = ed(a);
    s.text_visit = Some(v);
    s.tt.typing = Some(e);
    (did, drawn)
}

pub(super) fn refused(a: &mut App, why: TextRefused) {
    app_toast(
        a,
        match why {
            // TRANSLATORS: toasts while typing on a page of a notebook (about 1700 px at 44 px in bold): the box of text
            // typed in, or the page's text all together, is as long as it can be.
            TextRefused::BoxFull => tr("This text box is full."),
            _ => tr("No room for more text on this page."),
        },
        3000,
    );
}

/// f changes the text typed in (false: nothing changed), one step of its own undo; shown as a key's work is.
pub(super) fn typing_do(a: &mut App, f: impl FnOnce(&mut TextBuf) -> bool) {
    let from = Instant::now();
    let was = overlay(a);
    // (a paste's kind: a step of its own)
    let (_, drawn) = typing_step(a, EditKey::Kb(KbInput::Paste), now_ms(), |e| if f(&mut e.buf) { Did::Edited } else { Did::Nothing });
    typing_shown(a, &was, drawn, from);
}

/// The size, the face or the side chosen on the bar is the next box's too.
pub(super) fn style_chosen(a: &mut App, f: impl FnOnce(&mut Settings, &TextBox, f32)) {
    let dpi = a.dpi;
    let Some(b) = typing_box(a).map(|(b, _)| b.clone()) else { return };
    f(&mut a.settings, &b, dpi);
    ed(a).tt.chosen = true;
}

/// f changes the box typed in, not its text: its size, its face, the side its lines are set at. The text's own undo does
/// not know of it; the page's does, once the box is left.
pub(super) fn typing_style(a: &mut App, f: impl FnOnce(&mut TextBox)) {
    let from = Instant::now();
    let was = overlay(a);
    let Some(mut e) = ed(a).tt.typing.take() else { return };
    let Some(mut v) = ed(a).text_visit.take() else {
        ed(a).tt.typing = Some(e);
        return;
    };
    let mut b = TextBox { text: e.buf.text().to_string(), ..e.b.clone() };
    f(&mut b);
    match text_type(a, &mut v, b, e.look, &e.lay) {
        Ok((b, lay)) => (e.b, e.lay) = (b, lay),
        Err(why) => refused(a, why),
    }
    typing_scroll(a, &mut v, &mut e);
    let drawn = v.fresh();
    let s = ed(a);
    s.text_visit = Some(v);
    s.tt.typing = Some(e);
    typing_shown(a, &was, drawn, from);
}

/// The caret (and the anchor of what is selected) of the text typed in, put where they are asked for.
pub(super) fn typing_select(a: &mut App, anchor: usize, caret: usize) {
    let from = Instant::now();
    let was = overlay(a);
    let (_, drawn) = typing_step(a, EditKey::Kb(KbInput::SelectAll), now_ms(), |e| {
        e.buf.set_caret(anchor, false);
        e.buf.set_caret(caret, true);
        let links = text_link_spans(e.buf.text());
        links_kept_whole(&mut e.buf, &links, None, None);
        Did::Moved
    });
    typing_shown(a, &was, drawn, from);
}

/// Where bytes from..to of the text typed in are drawn, page px, a rectangle a line.
pub(super) fn typing_rects(a: &App, from: usize, to: usize) -> Vec<Rect> {
    typing_ref(a).map_or(Vec::new(), |e| e.lay.rects(from, to))
}

/// The same as one rectangle; for no bytes, the caret there.
pub(super) fn typing_area(a: &App, from: usize, to: usize) -> Rect {
    if from == to {
        return typing_ref(a).and_then(|e| e.lay.caret(from, false)).unwrap_or(RECT_EMPTY);
    }
    typing_rects(a, from, to).into_iter().fold(RECT_EMPTY, rect_union)
}

/// Key `key`, `n` times (a held one), and what it did shown in one refresh.
fn typing_key(a: &mut App, key: EditKey, n: u32, t: u32) -> Did {
    let from = Instant::now();
    let was = overlay(a);
    let (mut did, mut drawn) = (Did::Nothing, RECT_EMPTY);
    for _ in 0..n.max(1) {
        let (d, r) = typing_step(a, key, t, |e| {
            let Typing { buf, hist, lay, look, .. } = e;
            let (lines, sh) = lay.wrapped();
            let (links, was) = (text_link_spans(buf.text()), buf.caret());
            // (every link but the one the caret is in stands as its words: what is not seen is stepped over)
            let shut: Vec<LinkSpan> = links.iter().filter(|l| Some(l.start) != look.open).copied().collect();
            let mut act = |buf: &mut TextBuf, key: EditKey| edit_act(EditParts { buf, hist: &mut *hist, lay: lines, sh, top: Carry::None, readonly: false, dialect: Dialect::Md }, key);
            let did = match key {
                EditKey::PageUp | EditKey::PageDown => {
                    let one = if key == EditKey::PageUp { EditKey::Up(false) } else { EditKey::Down(false) };
                    (0..PAGE_LINES).fold(Did::Nothing, |did, _| if act(buf, one) == Did::Moved { Did::Moved } else { did })
                }
                _ => empty_link_act(buf, &links, look.open, key).or_else(|| seen_act(buf, &shut, key, false)).unwrap_or_else(|| act(buf, key)),
            };
            if did == Did::Moved {
                let back = buf.caret() < was;
                links_kept_whole(buf, &links, look.open, Some(back));
            }
            did
        });
        drawn = rect_union(drawn, r);
        if d == Did::Nothing {
            break;
        }
        did = d;
    }
    typing_shown(a, &was, drawn, from);
    did
}

/// A key of the on-screen keyboard's.
fn typing_live(a: &mut App, key: KbLive, n: u32) {
    let t = now_ms();
    match key {
        KbLive::Key(k) => {
            typing_key(a, EditKey::Kb(k), n, t);
            typed_char(a, k);
        }
        KbLive::Undo => {
            typing_key(a, EditKey::Undo, n, t);
        }
        KbLive::Redo => {
            typing_key(a, EditKey::Redo, n, t);
        }
        KbLive::Kana => {
            let from = Instant::now();
            let was = overlay(a);
            let (_, drawn) = typing_step(a, EditKey::Kb(KbInput::Paste), t, |e| {
                let at = e.buf.caret();
                let Some(c) = e.buf.text()[..at].chars().next_back() else { return Did::Nothing };
                let next = keyboard_kana_next(c);
                if next == c {
                    return Did::Nothing;
                }
                e.buf.set_caret(at - c.len_utf8(), false);
                e.buf.set_caret(at, true);
                if e.buf.replace_selection(next.encode_utf8(&mut [0u8; 4])) { Did::Edited } else { Did::Nothing }
            });
            typing_shown(a, &was, drawn, from);
        }
    }
}

/// A paired keyboard's key while a box is typed in: whether it was the box's (any other goes on to the shortcuts).
pub(super) fn text_key(a: &mut App, ev: &InEvent) -> bool {
    if ed_ref(a).tt.frame.is_some() && !covered(ed_ref(a)) && matches!(ev.value, 14 | 111) && ev.key_mods == 0 {
        frame_delete(a); // (Backspace and Delete take a framed box away)
        return true;
    }
    if !text_types(ed_ref(a)) {
        return false;
    }
    if ev.value == 1 && faces_close(a) {
        return true;
    }
    if let Some(did) = bar_key(ev.value, ev.key_mods) {
        ed(a).tt.hold = None;
        match did {
            BarKey::Button(b) => bar_act(a, b),
            BarKey::Lines(k) => typing_edits(a, |text, anchor, caret| md_lines_key(text, anchor, caret, k, Carry::None)),
        }
        return true;
    }
    let Some(key) = edit_key_of(ev.value, ev.key_mods) else { return false };
    if matches!(key, EditKey::Kb(KbInput::Char(_))) {
        ed(a).tt.paired = true;
        if ed_ref(a).tt.kb.open && keyboard_paired() {
            // (typed on the paired one: the one on the screen makes room)
            keys_toggle(a, false);
        }
    }
    ed(a).tt.hold = key.repeats().then(|| Hold { code: ev.value, key, at: now_ms().wrapping_add(KB_HOLD_MS).max(1) });
    match key {
        EditKey::Kb(KbInput::Cancel) => {
            text_leave(a);
        }
        EditKey::Save => {
            save_page(a);
        }
        EditKey::Find => {}
        _ => {
            typing_key(a, key, 1, if ev.t_ms != 0 { ev.t_ms } else { now_ms() });
            if let EditKey::Kb(k) = key {
                typed_char(a, k);
            }
        }
    }
    true
}

/// Whether what is typed goes into a box of the page: one is typed in, and nothing is over it (text_key's rule).
pub(super) fn text_types(s: &EditorState) -> bool {
    s.tt.typing() && !covered(s)
}

/// What a keyboard typed into the box since its last event, in its own layout (InType::Text). The first of it puts the
/// on-screen keyboard away, as a key's letter does.
pub(super) fn text_typed(a: &mut App, input: KbInput) {
    let s = ed(a);
    s.tt.hold = None;
    s.tt.paired = true;
    if s.tt.kb.open && keyboard_paired() {
        keys_toggle(a, false);
    }
    typing_key(a, EditKey::Kb(input), 1, now_ms());
    typed_char(a, input);
}

/// Something was typed: the second of `[[` begins a link to a note.
fn typed_char(a: &mut App, k: KbInput) {
    if k.typed_last('[') {
        typing_brackets(a);
    }
}

/// A finger, or the pen with the Text tool, held still at (x, y): the card of the typed link there, else with the Text tool
/// the frame of the box there, which the contact then drags. Whether it did anything.
pub(super) fn text_held(a: &mut App, x: f32, y: f32) -> bool {
    if text_card_held(a, x, y) {
        return true;
    }
    if !ed_ref(a).tt.on || out_of_typing(a, x, y).is_some_and(|d| d <= 2.5) {
        return false;
    }
    let (mut px, mut py) = (0.0, 0.0);
    to_page(ed_ref(a), x, y, &mut px, &mut py);
    let dpi = a.dpi;
    let Some(id) = ed_ref(a).open_page().and_then(|p| page_text_at(p, px.round() as i32, py.round() as i32, dpi)) else { return false };
    if !frame_open(a, id) {
        return false;
    }
    frame_held(a);
    let s = ed(a);
    s.owner = Owner::Text;
    s.tt.part = Part::Frame;
    press_begin(&mut s.tt.press, x, y, now_ms());
    true
}

/// What the bar's buttons do, from a paired keyboard.
enum BarKey {
    Button(TextBtn),
    Lines(LineKind),
}

/// Ctrl+K the link, and what the lines are made (textkeys.rs lines_key_of).
fn bar_key(code: i32, mods: u32) -> Option<BarKey> {
    if code == 37 && mods & (KEYMOD_CTRL | KEYMOD_META) as u32 != 0 && mods & (KEYMOD_ALT | KEYMOD_SHIFT) as u32 == 0 {
        return Some(BarKey::Button(TextBtn::Link));
    }
    lines_key_of(code, mods).map(BarKey::Lines)
}

/// A key let go: its hold ends.
pub(super) fn text_key_up(a: &mut App, ev: &InEvent) {
    let s = ed(a);
    if s.tt.hold.is_some_and(|h| h.code == ev.value) {
        s.tt.hold = None;
    }
}

/// An action (a key's, a gesture's, a button's) while a box is typed in: undo and redo are the text's own, Back and Close
/// menu leave the box, what only changes the view goes on (None), and anything else goes on once the box is left.
pub(super) fn text_action(a: &mut App, action: i32) -> Option<bool> {
    let typing = ed_ref(a).tt.typing();
    if !(typing || ed_ref(a).tt.frame.is_some()) || covered(ed_ref(a)) {
        return None;
    }
    match action {
        SHORTCUT_UNDO if typing => Some(typing_key(a, EditKey::Undo, 1, now_ms()) != Did::Nothing),
        SHORTCUT_REDO if typing => Some(typing_key(a, EditKey::Redo, 1, now_ms()) != Did::Nothing),
        SHORTCUT_CLOSE_MENU | SHORTCUT_GO_BACK | SHORTCUT_BACK if faces_close(a) => Some(true),
        SHORTCUT_CLOSE_MENU | SHORTCUT_GO_BACK | SHORTCUT_BACK | SHORTCUT_TEXT => Some(text_leave(a)),
        _ if VIEW_ACTIONS.contains(&action) => None,
        _ => {
            text_leave(a);
            None
        }
    }
}

// ---- contacts ----

/// Whether a pen's contact is the eraser's or its button's, which do on the page what they always do.
fn pen_erases(s: &EditorState, ev: &InEvent) -> bool {
    ev.eraser || s.hold_eraser || ev.side_button
}

fn keys_at(s: &EditorState, x: i32, y: i32) -> bool {
    s.tt.typing() && s.tt.kb.open && rect_contains(s.tt.kb.area, x, y)
}

/// Whether (x, y) is on the bar or the keyboard of the box typed in, or on a box's frame.
pub(super) fn text_over_at(a: &App, x: f32, y: f32) -> bool {
    let (s, ix, iy) = (ed_ref(a), x as i32, y as i32);
    bar_at(s, ix, iy) || keys_at(s, ix, iy) || frame_at(a, x, y)
}

/// Whether the pen coming down on the page is the tool's.
pub(super) fn text_takes_pen(s: &EditorState, ev: &InEvent) -> bool {
    s.tt.on && !pen_erases(s, ev)
}

/// A contact came down that is the tool's (text_over_at, text_takes_pen): Owner::Text until it is lifted.
pub(super) fn text_down(a: &mut App, ev: &InEvent) {
    let part = if bar_at(ed_ref(a), ev.x as i32, ev.y as i32) {
        Part::Bar
    } else if keys_at(ed_ref(a), ev.x as i32, ev.y as i32) {
        Part::Keys
    } else if frame_at(a, ev.x, ev.y) {
        Part::Frame
    } else if in_typing(a, ev.x, ev.y) {
        Part::Words
    } else {
        Part::Page
    };
    let s = ed(a);
    s.owner = Owner::Text;
    s.tt.part = part;
    s.tt.down_at = now_ms();
    s.tt.held = false;
    press_begin(&mut s.tt.press, ev.x, ev.y, ev.t_ms);
    match part {
        Part::Keys => keys_pointer(a, 0, ev),
        Part::Bar => bar_pointer(a, 0, ev),
        Part::Frame => frame_pointer(a, 0, ev),
        Part::Words => {
            typing_place(a, ev.x, ev.y, ev.key_mods & KEYMOD_SHIFT as u32 != 0);
        }
        _ => {}
    }
}

/// The rest of the contact (ph 1 a move, 2 its lift).
pub(super) fn text_pointer(a: &mut App, ph: i32, ev: &InEvent) {
    let part = ed_ref(a).tt.part;
    if ph == 2 {
        let s = ed(a);
        s.owner = Owner::None;
        s.tt.part = Part::None;
    }
    if part == Part::Keys {
        keys_pointer(a, ph, ev);
        return;
    }
    press_move(&mut ed(a).tt.press, ev.x, ev.y);
    if part == Part::Bar {
        bar_pointer(a, ph, ev);
        return;
    }
    if part == Part::Frame {
        frame_pointer(a, ph, ev);
        return;
    }
    let gone = touch_cancelled(ev);
    match part {
        Part::Words if ph == 1 && ed_ref(a).tt.press.moved => typing_place(a, ev.x, ev.y, true),
        Part::Words if ph == 2 && !gone && !ed_ref(a).tt.press.moved => keys_back(a),
        Part::Page => {
            let p = ed_ref(a).tt.press;
            let wide = width_drawn(a, &p);
            if ph == 1 {
                width_show(a, wide.as_ref().map_or(RECT_EMPTY, |b| outline_of(a, b, b.rect().h)));
            } else {
                width_show(a, RECT_EMPTY);
                match wide {
                    _ if gone => {}
                    Some(b) => {
                        typing_open(a, b, None);
                    }
                    None if !p.moved => text_tap(a, p.x0, p.y0),
                    None => {
                        text_leave(a);
                    }
                }
            }
        }
        _ => {}
    }
}

/// The on-screen keyboard's contact: the letter is on the page before the key is drawn let go.
fn keys_pointer(a: &mut App, ph: i32, ev: &InEvent) {
    let mut kb = ed_ref(a).tt.kb;
    let (r, key) = app_keyboard_pointer_split(a, &mut kb, ph, ev);
    let out = keyboard_live_take(&mut kb);
    ed(a).tt.kb = kb;
    if r == KbResult::Cancel {
        keys_toggle(a, false);
        return;
    }
    if let Some((k, n)) = out {
        ed(a).tt.paired = false;
        typing_live(a, k, n);
    }
    keys_show(a, key);
}

/// The part r of the keyboard drawn again as its keys are now (a key pressed or let go).
fn keys_show(a: &mut App, r: Rect) {
    if rect_is_empty(r) || !ed_ref(a).tt.kb.open {
        return;
    }
    let App { screen, ed, w, h, .. } = a;
    let clip = screen.clip;
    canvas_set_clip(screen, r);
    keyboard_draw(&mut ed.as_deref_mut().unwrap().tt.kb, screen, Rect { x: 0, y: 0, w: *w, h: *h });
    screen.clip = clip;
    app_invalidate(a, r, RefreshMode::Fast);
}

/// The box a pen drawn from p's start to its end draws the width of: None for one that is only a tap, or goes down more
/// than across.
fn width_drawn(a: &App, p: &Press) -> Option<TextBox> {
    let s = ed_ref(a);
    let page = s.open_page()?;
    let (dx, dy) = ((p.x - p.x0).abs(), (p.y - p.y0).abs());
    if page.readonly || dx < mm_to_px(DRAW_MIN_MM, a.dpi) || dx < dy {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (0.0, 0.0, 0.0, 0.0);
    to_page(s, p.x0, p.y0, &mut x0, &mut y0);
    to_page(s, p.x, p.y, &mut x1, &mut y1);
    Some(page_text_new_box_across(page, x0.min(x1) as i32, x0.max(x1) as i32, y0 as i32, next_style(a), a.dpi))
}

/// The outline of the width being drawn, in place of the one shown.
fn width_show(a: &mut App, now: Rect) {
    let was = std::mem::replace(&mut ed(a).tt.drawn, now);
    if was != now {
        let r = rect_inflate(rect_union(was, now), 2);
        compose(a, r);
        app_invalidate(a, r, RefreshMode::Fast);
    }
}

/// The caret where (x, y) of the screen is in the box typed in (extend: what is between is selected).
fn typing_place(a: &mut App, x: f32, y: f32, extend: bool) {
    let from = Instant::now();
    let was = overlay(a);
    let (mut px, mut py) = (0.0, 0.0);
    to_page(ed_ref(a), x, y, &mut px, &mut py);
    let (_, drawn) = typing_step(a, EditKey::Kb(KbInput::SelectAll), now_ms(), |e| {
        let (off, at_end) = e.lay.offset_at(px.round() as i32, py.round() as i32);
        let was = e.buf.sel();
        e.buf.set_caret_at(off, at_end, extend);
        let links = text_link_spans(e.buf.text());
        links_kept_whole(&mut e.buf, &links, e.look.open, None);
        if e.buf.sel() == was { Did::Nothing } else { Did::Moved }
    });
    typing_shown(a, &was, drawn, from);
}

/// How far (x, y) of the screen is outside the box typed in, mm: 0 in it, None with none.
fn out_of_typing(a: &App, x: f32, y: f32) -> Option<f32> {
    typing_ref(a)?;
    let r = rect_inflate(overlay(a).outline, -ui_px(10.0));
    let out = |v: f32, lo: i32, len: i32| (lo as f32 - v).max(v - (lo + len) as f32).max(0.0);
    Some(out(x, r.x, r.w).max(out(y, r.y, r.h)) * 25.4 / a.dpi)
}

/// Whether (x, y) of the screen is in the box typed in, where a tap puts the caret.
fn in_typing(a: &App, x: f32, y: f32) -> bool {
    out_of_typing(a, x, y).is_some_and(|d| d < 0.5)
}

/// Whether it is on its outline: a tap there shows its frame.
fn on_outline(a: &App, x: f32, y: f32) -> bool {
    out_of_typing(a, x, y).is_some_and(|d| (0.5..=2.5).contains(&d))
}

/// A tap with the Text tool, the pen's or a finger's: in the box typed in the caret goes to the letter; in another box
/// that one is typed in; on the paper the box typed in is left, or with none a new one starts there.
pub(super) fn text_tap(a: &mut App, x: f32, y: f32) {
    let (mut px, mut py) = (0.0, 0.0);
    to_page(ed_ref(a), x, y, &mut px, &mut py);
    let (px, py) = (px.round() as i32, py.round() as i32);
    let dpi = a.dpi;
    if in_typing(a, x, y) {
        typing_place(a, x, y, false);
        keys_back(a);
        return;
    }
    if on_outline(a, x, y) {
        let id = typing_ref(a).map_or(0, |e| e.b.id);
        if id != 0 {
            frame_open(a, id); // (with nothing typed there is no box to move)
        }
        return;
    }
    // (a task's box is checked, by the pen too)
    if let Some(t) = text_task_under(a, x, y) {
        text_task_tick(a, t);
        return;
    }
    let left = text_leave(a);
    let Some(p) = ed_ref(a).open_page() else { return };
    if px < 0 || py < 0 || px >= p.w || py >= p.h {
        return;
    }
    let b = match page_text_at(p, px, py, dpi).and_then(|id| page_text_get(p, id)) {
        Some(b) => b.clone(),
        None if left => return,
        None => page_text_new_box_as(p, px, py, next_style(a), dpi),
    };
    typing_open(a, b, Some((px, py)));
}

/// A finger's tap on the page: whether the tool took it (`spoiled`: the pen or a palm was near, which is no tap of its).
pub(super) fn text_finger_tap(a: &mut App, x: f32, y: f32, spoiled: bool) -> bool {
    if !ed_ref(a).tt.on {
        return false;
    }
    if !spoiled {
        text_tap(a, x, y);
    }
    true
}

// ---- drawn over the page ----

/// The caret of the box typed in, screen px (None: its line is not shown).
fn caret_at(a: &App) -> Option<Rect> {
    let e = typing_ref(a)?;
    let r = box_screen(ed_ref(a), e.lay.caret(e.buf.caret(), e.buf.at_end)?);
    let w = ui_px(4.0).max(2);
    Some(Rect { x: r.x - w / 2, y: r.y, w, h: r.h })
}

/// A box's outline, `h` tall, screen px: a little outside it, clear of its letters.
fn outline_of(a: &App, b: &TextBox, h: i32) -> Rect {
    let mut r = b.rect();
    r.h = r.h.max(h);
    rect_inflate(box_screen(ed_ref(a), r), ui_px(10.0))
}

fn overlay(a: &App) -> Overlay {
    let Some(e) = typing_ref(a) else { return Overlay::default() };
    let s = ed_ref(a);
    let (from, to) = e.buf.selection();
    let selected: Vec<Rect> = if to > from { e.lay.rects(from, to).into_iter().map(|r| box_screen(s, r)).collect() } else { Vec::new() };
    let caret = if to > from { RECT_EMPTY } else { caret_at(a).unwrap_or(RECT_EMPTY) };
    Overlay { caret, selected, outline: outline_of(a, &e.b, if e.b.fixed_h() || e.b.region != 0 { 0 } else { e.lay.height() }) }
}

/// A dotted outline, its dots a fixed step apart from its head down: a box that grows keeps those it has, so that its foot
/// alone is drawn again (outline_changed).
fn dotted(c: &mut Canvas, r: Rect) {
    let (t, on, off) = (ui_px(2.0).max(1), ui_px(4.0).max(2), ui_px(8.0).max(3));
    let step = (on + off) as usize;
    for x in (0..r.w).step_by(step) {
        let w = on.min(r.w - x);
        canvas_fill(c, Rect { x: r.x + x, y: r.y, w, h: t }, 0);
        canvas_fill(c, Rect { x: r.x + x, y: r.y + r.h - t, w, h: t }, 0);
    }
    for y in (0..r.h).step_by(step) {
        let h = on.min(r.h - y);
        canvas_fill(c, Rect { x: r.x, y: r.y + y, w: t, h }, 0);
        canvas_fill(c, Rect { x: r.x + r.w - t, y: r.y + y, w: t, h }, 0);
    }
}

/// The outline, the selection and the caret where they meet r (compose).
pub(super) fn text_draw(a: &mut App, r: Rect) {
    if !ed_ref(a).tt.on {
        return;
    }
    frame_draw(a, r);
    let (o, drawn) = (overlay(a), ed_ref(a).tt.drawn);
    let c = &mut a.screen;
    let clip = c.clip;
    canvas_set_clip(c, rect_intersect(clip, r));
    for line in [o.outline, drawn] {
        if rect_overlaps(line, r) {
            dotted(c, line);
        }
    }
    for q in &o.selected {
        canvas_invert(c, rect_intersect(*q, c.clip));
    }
    canvas_fill(c, o.caret, 0);
    c.clip = clip;
}

/// The keyboard and the bar where they meet r, over the page and under every sheet (compose).
pub(super) fn text_draw_keys(a: &mut App, r: Rect) {
    if !ed_ref(a).tt.typing() {
        return;
    }
    if ed_ref(a).tt.kb.open {
        draw_keys(a, r);
    }
    let top = dock_top_y(a);
    if ed_ref(a).tt.bar.rect.y != top && rect_contains_rect(r, Rect { x: 0, y: 0, w: a.w, h: a.h }) {
        bar_layout(a); // (the clock's bar over it came or went)
    }
    bar_draw(a, r);
}

fn draw_keys(a: &mut App, r: Rect) {
    let App { screen, ed, w, h, toast_floor, .. } = a;
    let kb = &mut ed.as_deref_mut().unwrap().tt.kb;
    if rect_overlaps(r, kb.area) {
        let clip = screen.clip;
        canvas_set_clip(screen, rect_intersect(clip, r));
        keyboard_draw(kb, screen, Rect { x: 0, y: 0, w: *w, h: *h });
        screen.clip = clip;
    }
    *toast_floor = kb.area.y;
}

/// What differs between two sets of rectangles.
fn unlike(a: &[Rect], b: &[Rect]) -> Vec<Rect> {
    a.iter().filter(|r| !b.contains(r)).chain(b.iter().filter(|r| !a.contains(r))).copied().collect()
}

/// Where the outline changed: its foot alone when only that moved (its dots start at the head).
fn outline_changed(was: Rect, now: Rect) -> Rect {
    if was == now {
        return RECT_EMPTY;
    }
    if (was.x, was.y, was.w) != (now.x, now.y, now.w) || rect_is_empty(was) || rect_is_empty(now) {
        return rect_inflate(rect_union(was, now), 2);
    }
    let (a, b) = ((was.y + was.h).min(now.y + now.h), (was.y + was.h).max(now.y + now.h));
    let t = ui_px(2.0).max(1) + 2;
    Rect { x: now.x - 2, y: a - t, w: now.w + 4, h: b - a + t + 2 }
}

/// What a key changed, on the screen: the page's lines `drawn` (page px), the caret, the selection and the outline that
/// were `was`. One fast refresh of the part they are in, or two when they are far apart; the page moved first where the
/// caret went out of sight.
/// Then the bar's buttons that say something else now.
fn typing_shown(a: &mut App, was: &Overlay, drawn: Rect, from: Instant) {
    if ed_ref(a).tt.typing() {
        lines_shown(a, was, drawn, from);
        bar_update(a);
    }
}

fn lines_shown(a: &mut App, was: &Overlay, drawn: Rect, from: Instant) {
    if typing_view(a) {
        compose_all(a, RefreshMode::Ui);
        app_flush(a);
        ed(a).tt.took = (from.elapsed().as_micros() as u64, Rect { x: 0, y: 0, w: a.w, h: a.h });
        return;
    }
    let now = overlay(a);
    let mut parts = unlike(&was.selected, &now.selected);
    if was.caret != now.caret {
        parts.extend([was.caret, now.caret]);
    }
    parts.push(outline_changed(was.outline, now.outline));
    parts.push(page_to_screen(a, drawn));
    let (top, foot) = typing_rows(a);
    let screen = Rect { x: 0, y: top, w: a.w, h: foot - top };
    parts = parts.into_iter().map(|r| rect_intersect(r, screen)).filter(|r| !rect_is_empty(*r)).collect();
    if parts.is_empty() {
        return;
    }
    let area = |r: Rect| r.w as i64 * r.h as i64;
    let all = parts.iter().fold(RECT_EMPTY, |u, r| rect_union(u, *r));
    if area(all) <= 3 * parts.iter().map(|r| area(*r)).sum::<i64>().max(area(screen) / 100) {
        parts = vec![all];
    }
    app_flush(a); // (a button just let go: on its own, not joined with the lines into one tall part)
    for r in &parts {
        compose(a, *r);
        app_invalidate(a, *r, RefreshMode::Fast);
        app_flush(a);
    }
    let s = ed(a);
    s.tt.settle = rect_union(s.tt.settle, all);
    settle_later(&mut s.tt);
    s.tt.took = (from.elapsed().as_micros() as u64, all);
}

/// The clean comes this long after the last thing drawn fast.
fn settle_later(tt: &mut TextTool) {
    tt.settle_at = now_ms().wrapping_add(SETTLE_MS).max(1);
}

/// Part r of the bar was drawn fast: it is cleaned with the text at the next pause.
pub(super) fn bar_settle(a: &mut App, r: Rect) {
    let tt = &mut ed(a).tt;
    tt.settle_bar = rect_union(tt.settle_bar, r);
    settle_later(tt);
}

// ---- the time between ----

/// From the editor's tick: a held key again when it is due, the keyboard's own, and the clean once typing pauses.
pub(super) fn text_tick(a: &mut App, now: u32) {
    let s = ed_ref(a);
    if s.owner == Owner::Text && matches!(s.tt.part, Part::Page | Part::Words) && !s.tt.held && !s.tt.press.moved && now.wrapping_sub(s.tt.down_at) >= HOLD_MS {
        let p = s.tt.press;
        ed(a).tt.held = true;
        if text_held(a, p.x0, p.y0) && ed_ref(a).tt.part != Part::Frame {
            ed(a).tt.part = Part::None; // (its lift does nothing more)
        }
    }
    if !ed_ref(a).open || !ed_ref(a).tt.typing() {
        return;
    }
    if let Some(h) = ed_ref(a).tt.hold {
        let late = now.wrapping_sub(h.at);
        if (late as i32) >= 0 && !display_fast_busy() {
            let due = 1 + late / KB_REPEAT_MS;
            let did = typing_key(a, h.key, due.min(KB_REPEAT_BATCH), now);
            let at = h.at.wrapping_add(due * KB_REPEAT_MS).max(1);
            // (nothing more to do, the start, the end or the most there can be: the hold ends)
            ed(a).tt.hold = (did != Did::Nothing && ed_ref(a).tt.typing()).then_some(Hold { at, ..h });
        }
    }
    if ed_ref(a).tt.kb.open {
        let mut kb = ed_ref(a).tt.kb;
        app_keyboard_tick(a, &mut kb, now);
        let out = keyboard_live_take(&mut kb);
        ed(a).tt.kb = kb;
        if let Some((k, n)) = out {
            typing_live(a, k, n);
        }
    }
    let s = ed(a);
    if s.tt.settle_at != 0 && s.tt.hold.is_none() && s.owner == Owner::None && (now.wrapping_sub(s.tt.settle_at) as i32) >= 0 {
        let parts = [s.tt.settle, s.tt.settle_bar];
        settled(&mut s.tt);
        for r in parts.into_iter().filter(|r| !rect_is_empty(*r)) {
            app_flush(a); // (each on its own: the page between them is clean)
            app_invalidate(a, r, RefreshMode::Ui);
        }
    }
}

// ---- for the scenario runner ----

/// `editor.texttool.KEY`: on, typing (the box typed in: its id, 0 one with nothing in it, empty for none), text, caret,
/// anchor, selection, first (its first line shown), lines, seen (the lines as they are drawn, " | " between), undo (the text's own steps), kb (1: the keyboard is up),
/// outline, caret_at (screen px), took (how long the last key took until its refresh was handed over, us), area (what
/// that refresh covered, w x h), rest (1: nothing waits for the clean), bar.NAME (textbar.rs bar_probe).
pub(super) fn text_tool_probe(a: &App, key: &str) -> Option<String> {
    let s = ed_ref(a);
    let rect = |r: Rect| if rect_is_empty(r) { String::new() } else { format!("{},{},{},{}", r.x, r.y, r.w, r.h) };
    match key {
        "on" => return Some((s.tt.on as i32).to_string()),
        "kb" => return Some((s.tt.kb.open as i32).to_string()),
        "frame" => return Some(frame_probe(s)),
        "took" => return Some(s.tt.took.0.to_string()),
        "area" => return Some(format!("{}x{}", s.tt.took.1.w, s.tt.took.1.h)),
        "rest" => return Some(((s.tt.settle_at == 0) as i32).to_string()),
        "typing" if s.tt.typing.is_none() => return Some(String::new()),
        _ => {}
    }
    if let Some(k) = key.strip_prefix("bar.") {
        return bar_probe(a, k);
    }
    let e = typing_ref(a)?;
    Some(match key {
        "typing" => e.b.id.to_string(),
        "text" => e.buf.text().replace('\n', "\\n"),
        "caret" => e.buf.caret().to_string(),
        "anchor" => e.buf.anchor().to_string(),
        "selection" => e.buf.selected().replace('\n', "\\n"),
        "first" => e.look.first.to_string(),
        "seen" => e.lay.seen(),
        "lines" => e.lay.line_count().to_string(),
        "undo" => e.hist.steps().0.to_string(),
        "outline" => rect(overlay(a).outline),
        "caret_at" => rect(overlay(a).caret),
        _ => return None,
    })
}

/// Where `tap panel texttool.NAME` taps: `key.K`, a key of the keyboard (done, del, cancel, shift, a character),
/// `bar.NAME`, a button of the bar (bar_point), `frame.NAME`, a part of a box's frame (frame_point), `caret`, or `outline`
/// (the box's, at its right edge).
pub(super) fn text_tool_point(a: &App, name: &str) -> Option<(f32, f32)> {
    let s = ed_ref(a);
    if let Some(k) = name.strip_prefix("key.") {
        return s.tt.typing().then(|| kb_key_point(&s.tt.kb, k)).flatten();
    }
    let r = match name {
        "caret" => caret_at(a)?,
        "outline" => {
            let r = overlay(a).outline;
            Rect { x: r.x + r.w - 1, y: r.y + r.h / 2, w: 2, h: 2 }
        }
        _ if name.starts_with("frame.") => frame_point(a, &name[6..])?,
        _ => bar_point(s, name.strip_prefix("bar.")?)?,
    };
    Some(((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32))
}
