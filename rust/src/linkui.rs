//! Link to Napture on the Kindle's side (2.4): the pairing card, the paired computers, and the two questions a paired
//! computer can bring (a PDF it sent, to import or not; a wish to watch the screen, to allow or not).
//!
//! Each is a sheet that is the app's, not a screen's, as the quick settings panel is (quick.rs): its contacts come
//! before the screen's, and app_flush overlays it for the present and puts the screen's own pixels back afterwards,
//! so a question comes up over the home screen, Settings, an app or a notebook alike, and going leaves the screen as
//! it was. It is overlaid after Live view's copy of the present is taken: nothing of a sheet is streamed, and Live
//! view's state is LIVE_PAIRING while the card is up, as for Share's card.
//!
//! The card is opened by Settings > Pair a computer only; the questions come up by themselves, one at a time, never
//! under a contact (a stroke being drawn, a finger) and only after QUIET_MS without input; a computer's ask to watch
//! comes up LIVE_ASK_SHOW_MS after it was asked even while input goes on, at the next lift. The code is drawn on the
//! card and nowhere else: never in a toast or the log, and Live view never streams it (the simulator's scenarios read
//! it through linkui_probe, as they read Share's).
//!
//! The link's state is link.rs's (the SERVER lane's contract: `pair_card_*`, `peers`, `forget*`, `push_*`,
//! `live_*`); this module only shows it and passes the user's answers back.

use crate::link::{self, LiveAsk, PairPhase, PeerInfo, PushOffer};
use crate::prelude::*;

/// Input-free time before a question comes up over what the user is doing.
pub const QUIET_MS: u32 = 1500;
/// How long a computer's ask to watch waits for a quiet moment at most: after it, the question comes up at the next
/// lift of the pen or finger, even while the user goes on writing (Napture stops asking 20 s after its first try,
/// link.rs's LIVE_ASK_MS). Never under a contact: a stroke is never cut. A PDF's question has no such limit.
pub const LIVE_ASK_SHOW_MS: u32 = 3000;

const H_CANCEL: i32 = 1;
const H_DONE: i32 = 2;
const H_IMPORT: i32 = 3;
const H_PDF_NO: i32 = 4;
const H_ALLOW: i32 = 5;
const H_LIVE_NO: i32 = 6;
const H_FORGET: i32 = 7;
const H_FORGET_ALL: i32 = 8;
const H_FORGET_ALL_YES: i32 = 9;
const H_FORGET_ALL_NO: i32 = 10;
const H_MORE: i32 = 11;

/// The sheet up, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Sheet {
    #[default]
    None,
    /// Settings > Pair a computer
    Card,
    /// Settings > Paired computers
    Peers,
    /// Forget all's question, over Paired computers
    ForgetAll,
    /// a paired computer's PDF, waiting for Import or Not now
    Pdf(PushOffer),
    /// a paired computer's wish to watch, waiting for Allow or Not now
    Live(LiveAsk),
}

/// The link's sheets and what they show.
#[derive(Default)]
pub struct LinkUi {
    sheet: Sheet,
    rect: Rect,
    hits: HitList,
    /// the pixels the sheet covers for the present under way
    under: Canvas,
    /// what the card shows, and the locked card's seconds as drawn
    card: Option<PairPhase>,
    locked_s: i32,
    /// Paired computers' list as drawn, and its page
    peers: Vec<PeerInfo>,
    page: usize,
    /// the row a contact on the sheet came down on, and whether it came before the sheet was seen (app_asked_seen)
    down: Option<(i32, i32)>,
    swallow: bool,
    /// a pen or finger is down (seen before any screen): no question comes up under it
    contact: bool,
    /// when the computer's ask to watch now waiting was first seen (LIVE_ASK_SHOW_MS counts from it)
    live_seen: Option<u32>,
    /// the device's name was given to the link
    named: bool,
}

/// The card's code as it is drawn: "123 456". The code's digits come as ASCII digits or as their values.
fn code_text(code: &[u8; 6]) -> String {
    let d: String = code.iter().map(|&b| if b <= 9 { (b'0' + b) as char } else { b as char }).collect();
    format!("{} {}", &d[..3], &d[3..])
}

/// A name from the network as a sheet shows it: control characters gone, at most `max` characters ("..." after).
fn shown_name(name: &str, max: usize) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim();
    if clean.chars().count() <= max {
        return clean.to_string();
    }
    format!("{}...", clean.chars().take(max.saturating_sub(1)).collect::<String>())
}

/// A date as Paired computers shows it (2026-12-08), from unix seconds.
fn date_text(t: i64) -> String {
    let tm = local_tm(t);
    format!("{:04}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
}

/// A paired computer's second line: when it paired and when it was last seen, as far as they are known.
fn peer_line(p: &PeerInfo) -> String {
    match (p.paired_at > 0, p.last_seen > 0) {
        // TRANSLATORS: Settings > Paired computers, the small line under a computer's name: the day it paired with this
        // Kindle and the day it last reached it (dates as 2026-12-08). About 1000 px at 36 px.
        (true, true) => cformat!(tr("Paired %s, last seen %s"), date_text(p.paired_at).as_str(), date_text(p.last_seen).as_str()),
        // TRANSLATORS: Settings > Paired computers, the small line under a computer's name: the day it paired with this
        // Kindle (as 2026-12-08); it has not reached the Kindle since.
        (true, false) => cformat!(tr("Paired %s"), date_text(p.paired_at).as_str()),
        // TRANSLATORS: Settings > Paired computers, the small line under a computer's name: the day it last reached
        // this Kindle (as 2026-12-08).
        (false, true) => cformat!(tr("Last seen %s"), date_text(p.last_seen).as_str()),
        (false, false) => String::new(),
    }
}

/// Whether a sheet of the link is up.
pub fn is_open(a: &App) -> bool {
    a.linkui.sheet != Sheet::None
}

/// For app.rs's tests: a computer's ask to watch is on the screen (`up`), or no sheet is.
#[cfg(test)]
pub(crate) fn test_sheet_up(a: &mut App, up: bool) {
    a.linkui.sheet = if up { Sheet::Live(LiveAsk { peer_name: "Desk".to_string(), serial: link::question_serial() }) } else { Sheet::None };
}

// --- Layout -------------------------------------------------------------------------------------------------------

const ROW_H: f32 = 140.0;
const GAP: f32 = 20.0;
const PEER_H: f32 = 150.0;

/// The rows of Paired computers one page holds (at least one).
fn peers_per_page(ah: i32) -> usize {
    let fixed = ui_px(120.0) + ui_px(72.0) + 2 * (ui_px(ROW_H) + ui_px(GAP));
    ((crate::library::sheet_room(ah) - fixed) / (ui_px(PEER_H) + ui_px(GAP))).max(1) as usize
}

/// The sheet's card for the screen as it is now.
fn sheet_rect(a: &App) -> Rect {
    let (aw, ah) = (a.w, a.h);
    let base = ui_px(120.0) + ui_px(72.0);
    let row = ui_px(ROW_H) + ui_px(GAP);
    let h = match &a.linkui.sheet {
        Sheet::None => return RECT_EMPTY,
        Sheet::Card => base + ui_px(420.0) + row,
        Sheet::ForgetAll => base + ui_px(200.0) + 2 * row,
        Sheet::Pdf(_) | Sheet::Live(_) => ui_px(72.0) + ui_px(330.0) + 2 * row,
        Sheet::Peers => {
            let n = a.linkui.peers.len();
            let per = peers_per_page(ah);
            let rows = if n == 0 { 0 } else if n <= per { n } else { per };
            let body = if n == 0 { ui_px(200.0) } else { rows as i32 * (ui_px(PEER_H) + ui_px(GAP)) };
            base + body + if n == 0 { row } else { 2 * row }
        }
    };
    crate::library::sheet_rect(aw, ah, h)
}

/// A button row as the Library's questions draw them: a frame, an icon and its label; the first of a question's
/// rows (`primary`) has the thick frame.
fn button(c: &mut Canvas, hits: &mut HitList, r: Rect, id: i32, arg: i32, icon: IconKind, label: &str, primary: bool) {
    ui_frame(c, r, ui_px(16.0), 255, true, 0);
    ui_frame(c, r, ui_px(16.0), 0, false, if primary { ui_px(6.0) } else { ui_px(3.0) });
    let side = r.h - ui_px(30.0);
    ui_icon(c, icon, Rect::new(r.x + ui_px(20.0), r.y + ui_px(15.0), side, side), 0);
    font_draw_left(c, FontFace::Bold, ui_text_size(), Rect::new(r.x + r.h + ui_px(10.0), r.y, r.w - r.h - ui_px(30.0), r.h), label, 0);
    hits_add(hits, r, id, arg);
}

/// The text of the card's body for a phase (the code itself is drawn apart, big).
fn card_text(phase: &PairPhase, locked_s: i32) -> String {
    match phase {
        // TRANSLATORS: the pairing card (Settings > Pair a computer) while it waits: what to do on the computer.
        // Napture is the desktop app's name. Up to three lines of about 1500 px at 44 px.
        PairPhase::Waiting => tr("On your computer, open Napture and choose this Kindle to pair. Its code shows here.").to_string(),
        // TRANSLATORS: the pairing card, over the six-digit code shown big under it.
        PairPhase::Code { .. } => tr("Type this code in Napture on your computer:").to_string(),
        // TRANSLATORS: the pairing card after too many wrong codes were typed on the computer; %d is the seconds
        // left, counted down by tens.
        PairPhase::Locked { .. } => cformat!(tr("Too many wrong codes. Try again in %d seconds."), locked_s),
        // TRANSLATORS: the pairing card once a computer paired; %s is the computer's name as it calls itself.
        PairPhase::Paired { name } => cformat!(tr("Paired with %s."), shown_name(name, 48).as_str()),
        // TRANSLATORS: the pairing card once its time is over (or after a pairing that did not finish).
        PairPhase::Ended => tr("This pairing has ended. Open Pair a computer again to pair.").to_string(),
    }
}

/// The locked card's seconds left, rounded up to tens (so the card is drawn again every ten seconds, not every one).
fn locked_seconds(until: u32, now: u32) -> i32 {
    let left = until.wrapping_sub(now) as i32;
    if left <= 0 {
        return 0;
    }
    (left + 9_999) / 10_000 * 10
}

fn draw(a: &mut App) {
    let rect = sheet_rect(a);
    let ah = a.h;
    let sheet = a.linkui.sheet.clone();
    let mut hits = HitList::default();
    let (rh, gap) = (ui_px(ROW_H), ui_px(GAP));
    let c = &mut a.screen;
    match &sheet {
        Sheet::None => return,
        Sheet::Card => {
            let phase = a.linkui.card.clone().unwrap_or(PairPhase::Waiting);
            let inner = ui_sheet(c, rect, tr("Pair a computer"));
            let text = card_text(&phase, a.linkui.locked_s);
            if let PairPhase::Code { code } = &phase {
                font_draw_wrapped(c, FontFace::Regular, ui_text_size(), Rect::new(inner.x, inner.y, inner.w, ui_px(130.0)), &text, 2, 0, true, 0);
                // (big, to read from arm's length while typing it on the computer)
                let big = Rect::new(inner.x, inner.y + ui_px(130.0), inner.w, ui_px(290.0) - gap);
                font_draw_centered(c, FontFace::Bold, ui_title_size() * 2.5, big, &code_text(code), 0);
            } else {
                font_draw_wrapped(c, FontFace::Regular, ui_text_size(), Rect::new(inner.x, inner.y, inner.w, ui_px(420.0) - gap), &text, 4, 0, true, 0);
            }
            let r = Rect::new(inner.x, inner.y + ui_px(420.0), inner.w, rh);
            match phase {
                PairPhase::Waiting | PairPhase::Code { .. } | PairPhase::Locked { .. } => {
                    // TRANSLATORS: the pairing card's button that closes it and ends the pairing.
                    button(c, &mut hits, r, H_CANCEL, 0, IconKind::Close, tr("Cancel"), false)
                }
                PairPhase::Paired { .. } | PairPhase::Ended => button(c, &mut hits, r, H_DONE, 0, IconKind::Check, tr("Done"), true),
            }
        }
        Sheet::Peers => {
            let inner = ui_sheet(c, rect, tr("Paired computers"));
            let peers = &a.linkui.peers;
            let mut y = inner.y;
            if peers.is_empty() {
                // TRANSLATORS: Settings > Paired computers with no computer paired. Up to two lines of about 1500 px at
                // 44 px.
                let none = tr("No computer is paired. Pair one with Pair a computer.");
                font_draw_wrapped(c, FontFace::Regular, ui_text_size(), Rect::new(inner.x, y, inner.w, ui_px(200.0) - gap), none, 2, 0, true, 0);
                y += ui_px(200.0);
            } else {
                let per = peers_per_page(ah);
                let pages = peers.len().div_ceil(per);
                let page = a.linkui.page.min(pages - 1);
                for (i, p) in peers.iter().enumerate().skip(page * per).take(per) {
                    let row = Rect::new(inner.x, y, inner.w, ui_px(PEER_H));
                    let fw = ui_px(330.0);
                    let text = Rect::new(row.x + ui_px(10.0), row.y, row.w - fw - ui_px(30.0), row.h);
                    let line = peer_line(p);
                    let name = shown_name(&p.name, 64);
                    if line.is_empty() {
                        font_draw_wrapped_name(c, FontFace::Bold, ui_text_size(), text, &name, 1, 0);
                    } else {
                        font_draw_wrapped_name(c, FontFace::Bold, ui_text_size(), Rect::new(text.x, text.y, text.w, text.h * 3 / 5), &name, 1, 0);
                        font_draw_left(c, FontFace::Regular, ui_small_size(), Rect::new(text.x, text.y + text.h * 3 / 5, text.w, text.h * 2 / 5), &line, 0);
                    }
                    let forget = Rect::new(row.x + row.w - fw, row.y + ui_px(15.0), fw, row.h - ui_px(30.0));
                    // TRANSLATORS: Settings > Paired computers, the button on a computer's row that forgets it: it has to
                    // pair again to reach this Kindle. One word, about 200 px at 44 px in bold.
                    button(c, &mut hits, forget, H_FORGET, i as i32, IconKind::LinkOff, tr("Forget"), false);
                    y += ui_px(PEER_H) + gap;
                }
                let r = Rect::new(inner.x, y, inner.w, rh);
                if pages > 1 {
                    // TRANSLATORS: Settings > Paired computers, when they fill more than one page: the button that shows
                    // the next page; %d is the page shown, %d the pages there are ("Page 1 of 2").
                    let label = cformat!(tr("Page %d of %d"), page as i32 + 1, pages as i32);
                    let half = (r.w - gap) / 2;
                    // TRANSLATORS: Settings > Paired computers, the button that forgets every paired computer at once
                    // (it asks first).
                    button(c, &mut hits, Rect::new(r.x, r.y, half, r.h), H_FORGET_ALL, 0, IconKind::Trash, tr("Forget all"), false);
                    button(c, &mut hits, Rect::new(r.x + half + gap, r.y, half, r.h), H_MORE, 0, IconKind::Next, &label, false);
                } else {
                    button(c, &mut hits, r, H_FORGET_ALL, 0, IconKind::Trash, tr("Forget all"), false);
                }
                y += rh + gap;
            }
            button(c, &mut hits, Rect::new(inner.x, y, inner.w, rh), H_DONE, 0, IconKind::Check, tr("Done"), true);
        }
        Sheet::ForgetAll => {
            // TRANSLATORS: the question before Forget all forgets every computer paired through Napture.
            let inner = ui_sheet(c, rect, tr("Forget all paired computers?"));
            // TRANSLATORS: under Forget all's question: what it means. Up to two lines of about 1500 px at 44 px.
            let what = tr("Each computer has to pair again to reach this Kindle.");
            font_draw_wrapped(c, FontFace::Regular, ui_text_size(), Rect::new(inner.x, inner.y, inner.w, ui_px(200.0) - gap), what, 2, 0, true, 0);
            let y = inner.y + ui_px(200.0);
            button(c, &mut hits, Rect::new(inner.x, y, inner.w, rh), H_FORGET_ALL_YES, 0, IconKind::Trash, tr("Forget all"), true);
            button(c, &mut hits, Rect::new(inner.x, y + rh + gap, inner.w, rh), H_FORGET_ALL_NO, 0, IconKind::Close, tr("Cancel"), false);
        }
        Sheet::Pdf(o) => {
            let inner = ui_sheet(c, rect, "");
            // TRANSLATORS: the question when a computer paired through Napture sent a PDF: its file's name (cut short
            // with "..." when long) and the computer's name. Import puts it in the Library; Not now deletes it. Up to
            // three lines of about 1500 px at 44 px in bold.
            let q = cformat!(tr("Import \"%s\" from %s?"), shown_name(&o.name, 60).as_str(), shown_name(&o.peer_name, 40).as_str());
            font_draw_wrapped(c, FontFace::Bold, ui_title_size(), Rect::new(inner.x, inner.y, inner.w, ui_px(230.0)), &q, 3, 0, true, 0);
            let size = crate::browser::size_label(o.size);
            font_draw_centered(c, FontFace::Regular, ui_text_size(), Rect::new(inner.x, inner.y + ui_px(230.0), inner.w, ui_px(100.0) - gap), &size, 0);
            let y = inner.y + ui_px(330.0);
            button(c, &mut hits, Rect::new(inner.x, y, inner.w, rh), H_IMPORT, 0, IconKind::Pdf, tr("Import"), true);
            // TRANSLATORS: the second answer to a paired computer's PDF (it is deleted) or to its wish to watch the
            // screen (it is told no). About 600 px at 44 px in bold.
            button(c, &mut hits, Rect::new(inner.x, y + rh + gap, inner.w, rh), H_PDF_NO, 0, IconKind::Close, tr("Not now"), false);
        }
        Sheet::Live(q) => {
            let inner = ui_sheet(c, rect, "");
            // TRANSLATORS: the question when a computer paired through Napture asks to show this screen live (Live
            // view); %s is the computer's name. Up to two lines of about 1500 px at 44 px in bold.
            let ask = cformat!(tr("Let %s watch this screen?"), shown_name(&q.peer_name, 40).as_str());
            font_draw_wrapped(c, FontFace::Bold, ui_title_size(), Rect::new(inner.x, inner.y, inner.w, ui_px(200.0)), &ask, 2, 0, true, 0);
            // TRANSLATORS: under the question to watch the screen: the computer can only look. Up to two lines of about
            // 1500 px at 44 px.
            let only = tr("It can only watch: it cannot write or tap. The Live view icon shows while it does.");
            font_draw_wrapped(c, FontFace::Regular, ui_text_size(), Rect::new(inner.x, inner.y + ui_px(200.0), inner.w, ui_px(130.0) - gap), only, 2, 0, true, 0);
            let y = inner.y + ui_px(330.0);
            // TRANSLATORS: the first answer to a paired computer's wish to watch the screen. About 600 px at 44 px in bold.
            button(c, &mut hits, Rect::new(inner.x, y, inner.w, rh), H_ALLOW, 0, IconKind::Eye, tr("Allow"), true);
            button(c, &mut hits, Rect::new(inner.x, y + rh + gap, inner.w, rh), H_LIVE_NO, 0, IconKind::Close, tr("Not now"), false);
        }
    }
    let u = &mut a.linkui;
    u.rect = rect;
    u.hits = hits;
}

// --- Showing and hiding -------------------------------------------------------------------------------------------

/// Puts `sheet` up in place of the one up (if any): both places are refreshed, and the new sheet has not been seen
/// yet (app_ask), so a contact that came down before its frame reached the panel answers nothing.
fn show(a: &mut App, sheet: Sheet) {
    let old = if is_open(a) { a.linkui.rect } else { RECT_EMPTY };
    canvas_free(&mut a.linkui.under);
    a.linkui.sheet = sheet;
    a.linkui.down = None;
    a.linkui.swallow = false;
    let r = sheet_rect(a);
    a.linkui.rect = r;
    app_ask(a);
    app_invalidate(a, rect_union(old, r), RefreshMode::Ui);
}

/// Takes the sheet away: its place is refreshed from the screen, which was never drawn over.
fn hide(a: &mut App) {
    if !is_open(a) {
        return;
    }
    let r = a.linkui.rect;
    let u = &mut a.linkui;
    canvas_free(&mut u.under);
    u.sheet = Sheet::None;
    u.rect = RECT_EMPTY;
    u.down = None;
    u.swallow = false;
    hits_clear(&mut u.hits);
    app_invalidate(a, r, RefreshMode::Ui);
}

/// Settings > Pair a computer: the card opens (link::pair_card_open), discovery announces the Kindle while it is up,
/// and Live view streams nothing of the screen. Only with the link on: the computer reaches the Kindle through it.
pub fn card_open(a: &mut App) {
    if !a.settings.link_on {
        // TRANSLATORS: a toast: Settings > Pair a computer while Link to Napture is off. About 1700 px at 44 px in bold.
        app_toast(a, tr("Turn on Link to Napture first."), 3000);
        return;
    }
    live_set_state(LIVE_PAIRING); // (before the code can be drawn: it is never streamed)
    // (link.rs opens discovery's window with the card, and not while pairing is locked: nothing is announced then)
    let card = link::pair_card_open(now_ms());
    a.linkui.card = Some(card.phase);
    a.linkui.locked_s = 0;
    show(a, Sheet::Card);
    qlog!("link: the pairing card is open");
}

/// The card closes (Cancel, Done, the link going off, sleep): the pairing under way ends, the announcements stop, and
/// Live view streams the screen again (unless the Kindle is going to sleep, whose own state it then has).
fn card_close(a: &mut App, redraw: bool) {
    link::pair_card_close();
    crate::linkfind::pairing_window(false);
    a.linkui.card = None;
    if !a.asleep {
        live_set_state(LIVE_AWAKE);
    }
    if redraw {
        hide(a);
    } else {
        silent(a);
    }
    qlog!("link: the pairing card is closed");
}

/// Settings > Paired computers.
pub fn peers_open(a: &mut App) {
    a.linkui.peers = link::peers();
    a.linkui.page = 0;
    show(a, Sheet::Peers);
}

/// The sheet goes without a refresh (sleep, or a redraw of the whole screen coming anyway).
fn silent(a: &mut App) {
    let u = &mut a.linkui;
    canvas_free(&mut u.under);
    u.sheet = Sheet::None;
    u.rect = RECT_EMPTY;
    u.down = None;
    hits_clear(&mut u.hits);
}

/// Link to Napture was turned off: the card closes; a question up goes (the server is gone, and its asks with it).
pub fn link_off(a: &mut App) {
    match a.linkui.sheet {
        Sheet::Card => card_close(a, true),
        Sheet::Pdf(_) | Sheet::Live(_) => hide(a),
        _ => {}
    }
}

/// The Kindle goes to sleep: the card closes (its pairing ends), and any other sheet goes with no refresh. A question
/// still asked comes up again after the wake, at a quiet moment.
pub fn linkui_sleep(a: &mut App) {
    if a.linkui.sheet == Sheet::Card {
        card_close(a, false);
    } else {
        silent(a);
    }
    a.linkui.contact = false;
}

pub fn linkui_free(a: &mut App) {
    canvas_free(&mut a.linkui.under);
}

/// Whether a question may come up now: no contact down, no input for QUIET_MS, no other sheet of the app's up.
fn quiet(a: &App, now: u32) -> bool {
    lifted(a) && now.wrapping_sub(a.last_input) as i32 >= QUIET_MS as i32
}

/// No contact down (no stroke being drawn, no finger) and no other sheet of the app's up.
fn lifted(a: &App) -> bool {
    !a.linkui.contact && !a.pen_action_down && !a.quick.open
}

/// Every tick: the device's name given to the link once; the card follows the link's state; a question asked comes up
/// at a quiet moment, and one no longer asked goes.
pub fn linkui_tick(a: &mut App, now: u32) {
    if !a.linkui.named && a.settings.link_on {
        a.linkui.named = true;
        link::set_device_name(&crate::library::device_name());
    }
    if a.asleep {
        return;
    }
    let live = link::live_pending();
    a.linkui.live_seen = match (&live, a.linkui.live_seen) {
        (Some(_), None) => Some(now),
        (Some(_), seen) => seen,
        (None, _) => None,
    };
    match a.linkui.sheet.clone() {
        Sheet::Card => {
            let phase = link::pair_card_state(now).phase;
            let secs = if let PairPhase::Locked { until } = phase { locked_seconds(until, now) } else { 0 };
            if a.linkui.card.as_ref() != Some(&phase) || secs != a.linkui.locked_s {
                if matches!(phase, PairPhase::Paired { .. }) {
                    qlog!("link: a computer paired from the card");
                }
                a.linkui.card = Some(phase);
                a.linkui.locked_s = secs;
                let r = a.linkui.rect;
                app_invalidate(a, r, RefreshMode::Ui);
            }
        }
        // (a sheet is its question's by number: one that went, and another as alike as can be in its place, is not it)
        Sheet::Pdf(o) => {
            if link::push_pending().map(|p| p.serial) != Some(o.serial) {
                // (no answer in time, or the computer took it back: nothing was imported)
                hide(a);
                app_toast(a, tr("Not imported."), 3000);
            }
        }
        Sheet::Live(q) => {
            if link::live_pending().map(|p| p.serial) != Some(q.serial) {
                hide(a);
            }
        }
        Sheet::Peers | Sheet::ForgetAll => {}
        Sheet::None => {
            // (an ask to watch waits for a quiet moment, LIVE_ASK_SHOW_MS at most, then for a lift only)
            let waited = a.linkui.live_seen.is_some_and(|t| now.wrapping_sub(t) as i32 >= LIVE_ASK_SHOW_MS as i32);
            if let Some(q) = live {
                if quiet(a, now) || (waited && lifted(a)) {
                    show(a, Sheet::Live(q));
                }
                return;
            }
            if !quiet(a, now) {
                return;
            }
            if let Some(o) = link::push_pending() {
                show(a, Sheet::Pdf(o));
            }
        }
    }
}

// --- Contacts -----------------------------------------------------------------------------------------------------

/// The number of the question the sheet up shows (0, which no question has, for none): its answer goes to it alone.
fn shown_serial(a: &App) -> u32 {
    match &a.linkui.sheet {
        Sheet::Pdf(o) => o.serial,
        Sheet::Live(q) => q.serial,
        _ => 0,
    }
}

fn act(a: &mut App, id: i32, arg: i32) {
    match id {
        H_CANCEL => card_close(a, true),
        H_DONE if a.linkui.sheet == Sheet::Card => card_close(a, true),
        H_DONE => hide(a),
        H_IMPORT => {
            link::push_answer(shown_serial(a), true);
            hide(a);
            qlog!("link: the user imports a PDF from a paired computer");
        }
        H_PDF_NO => {
            link::push_answer(shown_serial(a), false);
            hide(a);
            app_toast(a, tr("Not imported."), 3000);
        }
        H_ALLOW => {
            link::live_answer(shown_serial(a), true);
            hide(a);
            qlog!("link: the user lets a paired computer watch");
        }
        H_LIVE_NO => {
            link::live_answer(shown_serial(a), false);
            hide(a);
        }
        H_FORGET => {
            let Some(p) = a.linkui.peers.get(arg as usize).cloned() else { return };
            if link::forget(&p.id) {
                // TRANSLATORS: a toast after Forget on Settings > Paired computers; %s is the computer's name.
                app_toast(a, &cformat!(tr("Forgot %s."), shown_name(&p.name, 40).as_str()), 3000);
                qlog!("link: the user forgot a paired computer");
            }
            a.linkui.peers = link::peers();
            let per = peers_per_page(a.h);
            a.linkui.page = a.linkui.page.min(a.linkui.peers.len().saturating_sub(1) / per);
            show(a, Sheet::Peers);
        }
        H_FORGET_ALL => show(a, Sheet::ForgetAll),
        H_FORGET_ALL_YES => {
            link::forget_all();
            // TRANSLATORS: a toast after Forget all on Settings > Paired computers.
            app_toast(a, tr("Every paired computer is forgotten."), 3000);
            qlog!("link: the user forgot every paired computer");
            a.linkui.peers = link::peers();
            a.linkui.page = 0;
            show(a, Sheet::Peers);
        }
        H_FORGET_ALL_NO => show(a, Sheet::Peers),
        H_MORE => {
            let per = peers_per_page(a.h);
            let pages = a.linkui.peers.len().div_ceil(per).max(1);
            a.linkui.page = (a.linkui.page + 1) % pages;
            show(a, Sheet::Peers);
        }
        _ => {}
    }
}

/// Every event, before the screen's: contacts are noted (a question waits for their lift), and while a sheet is up
/// its contacts are its own: only a tap that came down after the sheet was seen and lifts on the row it came down on
/// answers; any other contact, on the sheet or off it, does nothing, and no stroke starts under it. Returns whether
/// the event was the sheet's (the screen must not see it).
pub fn linkui_event(a: &mut App, ev: &InEvent) -> bool {
    let ph = app_pointer_phase(ev);
    match ph {
        0 => a.linkui.contact = true,
        2 => a.linkui.contact = false,
        _ => {}
    }
    if a.asleep || !is_open(a) {
        return false;
    }
    if ph < 0 {
        return matches!(ev.type_, InType::PinchBegin | InType::PinchMove | InType::PinchEnd | InType::Gesture);
    }
    if touch_cancelled(ev) {
        a.linkui.down = None;
        return true;
    }
    let at = hits_find(&a.linkui.hits, ev.x, ev.y).map(|h| (h.id, h.arg));
    if ph == 0 {
        a.linkui.swallow = !app_asked_seen(a, ev);
        a.linkui.down = at;
        return true;
    }
    if ph != 2 {
        return true;
    }
    let (swallow, down) = (a.linkui.swallow, a.linkui.down.take());
    a.linkui.swallow = false;
    if swallow || at.is_none() || at != down {
        return true;
    }
    if let Some((id, arg)) = at {
        act(a, id, arg);
    }
    true
}

/// A key or a controller's button while a sheet is up, before any keyboard, app, dialog or shortcut: none reaches the
/// screen under it (a page turner turns no page under a question). Esc, and the device's Back, answer the sheet's
/// Cancel or Not now (Done on Paired computers), once its frame has reached the panel (app_asked_seen); every other
/// key and button, Enter too, does nothing: a key never says yes, as Allow and Import are taps only. A key's release
/// is not taken (what it ends, Erase while held, ends). True when the sheet took the key.
pub fn linkui_key(a: &mut App, ev: &InEvent) -> bool {
    const ESC: i32 = 1;
    const BACK: i32 = 158;
    if a.asleep || !is_open(a) || ev.type_ != InType::Key {
        return false;
    }
    if !ev.gamepad && (ev.value == ESC || ev.value == BACK) && app_asked_seen(a, ev) {
        let no = match a.linkui.sheet {
            Sheet::Card => H_CANCEL,
            Sheet::Peers => H_DONE,
            Sheet::ForgetAll => H_FORGET_ALL_NO,
            Sheet::Pdf(_) => H_PDF_NO,
            Sheet::Live(_) => H_LIVE_NO,
            Sheet::None => return false,
        };
        act(a, no, 0);
    }
    true
}

// --- The present --------------------------------------------------------------------------------------------------

/// The overlay for the present (after Live view took its copy): copies what the sheet covers, draws it, and leaves the
/// screen's own pixels for linkui_uncover after the present. A sheet whose place moved (a turn) is drawn at its new
/// place and has not been seen there yet.
pub fn linkui_cover(a: &mut App, dirty: &mut Rect) -> bool {
    if !is_open(a) {
        return false;
    }
    let old = a.linkui.rect;
    let now = sheet_rect(a);
    if now != old {
        *dirty = rect_union(*dirty, old);
        a.linkui.rect = now;
        app_ask(a);
    }
    if !rect_overlaps(*dirty, now) {
        return false;
    }
    *dirty = rect_union(*dirty, now);
    canvas_free(&mut a.linkui.under);
    if canvas_init(&mut a.linkui.under, now.w, now.h) != 0 {
        return false;
    }
    canvas_blit(&mut a.linkui.under, &a.screen, now, 0, 0);
    draw(a);
    true
}

pub fn linkui_uncover(a: &mut App) {
    if a.linkui.under.px.is_empty() {
        return;
    }
    let (w, h) = (a.linkui.under.w, a.linkui.under.h);
    let r = a.linkui.rect;
    canvas_blit(&mut a.screen, &a.linkui.under, Rect::new(0, 0, w, h), r.x, r.y);
    canvas_free(&mut a.linkui.under);
}

/// What the sheet covers on the panel (the screen guard leaves it out of its comparison).
pub fn linkui_rect(a: &App) -> Rect {
    if is_open(a) {
        a.linkui.rect
    } else {
        RECT_EMPTY
    }
}

// --- The runner ---------------------------------------------------------------------------------------------------

/// The runner's tap targets (`tap library linkui.NAME`, on any screen): cancel, done, import, pdf.no, allow, live.no,
/// forget.N (N the row on the page, from 0), forget-all, forget-all.yes, forget-all.no, more.
pub fn control_point(a: &App, name: &str) -> Option<(f32, f32)> {
    if !is_open(a) {
        return None;
    }
    let (id, arg) = match name {
        "cancel" => (H_CANCEL, 0),
        "done" => (H_DONE, 0),
        "import" => (H_IMPORT, 0),
        "pdf.no" => (H_PDF_NO, 0),
        "allow" => (H_ALLOW, 0),
        "live.no" => (H_LIVE_NO, 0),
        "forget-all" => (H_FORGET_ALL, 0),
        "forget-all.yes" => (H_FORGET_ALL_YES, 0),
        "forget-all.no" => (H_FORGET_ALL_NO, 0),
        "more" => (H_MORE, 0),
        n => {
            let i = n.strip_prefix("forget.")?.parse::<i32>().ok()?;
            let per = peers_per_page(a.h) as i32;
            (H_FORGET, a.linkui.page as i32 * per + i)
        }
    };
    a.linkui.hits.h.iter().find(|h| h.id == id && h.arg == arg).map(|h| ((h.r.x + h.r.w / 2) as f32, (h.r.y + h.r.h / 2) as f32))
}

/// The runner's keys (`linkui.*`): sheet (none, card, peers, forget-all, pdf, live), phase (the card's: waiting,
/// code, locked, paired, ended), code (the card's code as drawn, while it shows one), text (the card's text), ask
/// (a question's words), peers (Paired computers' names as listed, joined by |), page, rect; and, in sim builds,
/// link.* (link.rs `sim_probe`: begins, answers, peers, name).
pub fn linkui_probe(a: &App, key: &str, out: &mut String, cap: usize) -> i32 {
    let u = &a.linkui;
    let text: String = match key {
        "sheet" => match &u.sheet {
            Sheet::None => "none",
            Sheet::Card => "card",
            Sheet::Peers => "peers",
            Sheet::ForgetAll => "forget-all",
            Sheet::Pdf(_) => "pdf",
            Sheet::Live(_) => "live",
        }
        .to_string(),
        "phase" => match (&u.sheet, &u.card) {
            (Sheet::Card, Some(PairPhase::Waiting)) => "waiting",
            (Sheet::Card, Some(PairPhase::Code { .. })) => "code",
            (Sheet::Card, Some(PairPhase::Locked { .. })) => "locked",
            (Sheet::Card, Some(PairPhase::Paired { .. })) => "paired",
            (Sheet::Card, Some(PairPhase::Ended)) => "ended",
            _ => "",
        }
        .to_string(),
        "code" => match (&u.sheet, &u.card) {
            (Sheet::Card, Some(PairPhase::Code { code })) => code_text(code),
            _ => String::new(),
        },
        "text" => match (&u.sheet, &u.card) {
            (Sheet::Card, Some(p)) => card_text(p, u.locked_s),
            _ => String::new(),
        },
        "ask" => match &u.sheet {
            Sheet::Pdf(o) => cformat!(tr("Import \"%s\" from %s?"), shown_name(&o.name, 60).as_str(), shown_name(&o.peer_name, 40).as_str()),
            Sheet::Live(q) => cformat!(tr("Let %s watch this screen?"), shown_name(&q.peer_name, 40).as_str()),
            _ => String::new(),
        },
        "peers" => u.peers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join("|"),
        "page" => u.page.to_string(),
        "rect" => {
            if is_open(a) {
                format!("{} {} {} {}", u.rect.x, u.rect.y, u.rect.w, u.rect.h)
            } else {
                String::new()
            }
        }
        _ => {
            #[cfg(feature = "sim")]
            if let Some(k) = key.strip_prefix("link.") {
                if let Some(v) = link::sim_probe(k) {
                    csnprintf!(out, cap, "%s", v.as_str());
                    return 0;
                }
            }
            return -1;
        }
    };
    csnprintf!(out, cap, "%s", text.as_str());
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_drawn_as_two_groups_of_three_from_either_spelling() {
        assert_eq!(code_text(b"482193"), "482 193");
        assert_eq!(code_text(&[4, 8, 2, 1, 9, 3]), "482 193");
        assert_eq!(code_text(b"000017"), "000 017");
    }

    #[test]
    fn a_name_from_the_network_is_shown_clean_and_short() {
        assert_eq!(shown_name("  Lucía's\u{7}Mac \n", 40), "Lucía'sMac");
        assert_eq!(shown_name("abcdefghij", 5), "abcd...");
        assert_eq!(shown_name("abcde", 5), "abcde");
    }

    #[test]
    fn the_locked_card_counts_down_by_tens() {
        assert_eq!(locked_seconds(60_000, 0), 60);
        assert_eq!(locked_seconds(60_000, 1), 60);
        assert_eq!(locked_seconds(60_000, 10_001), 50);
        assert_eq!(locked_seconds(60_000, 59_999), 10);
        assert_eq!(locked_seconds(60_000, 60_000), 0);
        // (the clock wraps)
        assert_eq!(locked_seconds(5_000, u32::MAX - 4_999), 10);
    }

    #[test]
    fn a_peer_line_says_what_is_known() {
        let p = |paired_at, last_seen| PeerInfo { id: link::PeerId("a".into()), name: "Mac".into(), paired_at, last_seen };
        assert_eq!(peer_line(&p(0, 0)), "");
        assert!(peer_line(&p(1_765_238_400, 0)).starts_with("Paired 20"));
        assert!(peer_line(&p(0, 1_765_238_400)).starts_with("Last seen 20"));
        assert!(peer_line(&p(1_765_238_400, 1_765_238_400)).contains(", last seen 20"));
    }

    // The card's text never carries the code (the code is drawn on its own, big, on the card only).
    #[test]
    fn the_cards_text_never_holds_the_code() {
        let code = PairPhase::Code { code: *b"482193" };
        assert!(!card_text(&code, 0).contains("482"));
        assert!(!card_text(&code, 0).contains("193"));
    }
}
