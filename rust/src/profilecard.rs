//! profilecard.rs: the calling card (docs/DESIGN.md, The calling card): the profile page folded, for a place that has not the
//! room for a page. `card_draw`, the one function that draws it, what its owner chooses for it, and the card as bytes: a
//! card another device could draw.
//!
//! - A card says nothing the page does not say: the picture, the name, the line by hand, the typed line, three lines of the
//!   Ledger, four stamps. What is off the page is off the card.
//! - `CardView` has all of it and nothing that points anywhere: it is drawn alike from a page and from bytes.
//! - Three sizes, chosen by the room (`card_size`): large and middle in its owner's look, whatever is in use here, and a row
//!   for a list, in the look in use. Each is planned first and then drawn (`Plan`), so that how high it wants to be and what
//!   it leaves out come from what it draws and from nothing else. A part that is not there leaves no hole.
//! - The bytes are read as a stranger's: every length is checked against what is there, nothing is made as large as a number
//!   says, and ink is held to all that a sticker's file is before anything is drawn from it.

use crate::globalui::gui_page_title_px;
use crate::prelude::*;
use crate::profilefile::*;
use crate::profileview::*;
use crate::theme::{Corners, Relief, Strokes};

/// How many lines of the Ledger and how many stamps a card has room for.
pub const CARD_FACTS: usize = 3;
pub const CARD_STAMPS: usize = 4;
/// The width a large card is laid out for, in px at 300 dpi: wider, all of it is drawn larger.
pub const CARD_W: i32 = 1572;

/// A card: all that is on it.
#[derive(Clone, Debug, Default)]
pub struct CardView {
    /// its owner's look, by the ids in settings.ini; no font: the theme's own
    pub theme: String,
    pub font: String,
    pub name: String,
    /// the typed line
    pub line: String,
    /// the line by hand
    pub hand: Option<Group>,
    pub picture: Option<Art>,
    /// by their ids in profile.ini, in the page's order
    pub facts: Vec<(&'static str, FactValue)>,
    pub stamps: Vec<(&'static str, Option<Month>)>,
    /// it is its owner who looks: a name that is missing is asked for
    pub own: bool,
}
impl CardView {
    /// Nothing is on it.
    pub fn is_empty(&self) -> bool {
        self.name.is_empty() && self.line.is_empty() && self.hand.is_none() && self.picture.is_none() && self.facts.is_empty() && self.stamps.is_empty()
    }
}

// ---- what is on it ----

/// The two things its owner chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardPart {
    Facts,
    Stamps,
}
impl CardPart {
    /// How many of them a card has room for.
    pub fn most(self) -> usize {
        match self {
            CardPart::Facts => CARD_FACTS,
            CardPart::Stamps => CARD_STAMPS,
        }
    }
    fn chosen(self, p: &Profile) -> Option<&Vec<String>> {
        match self {
            CardPart::Facts => p.card_facts.as_ref(),
            CardPart::Stamps => p.card_stamps.as_ref(),
        }
    }
    fn on_page(self, p: &Profile) -> bool {
        let word = match self {
            CardPart::Facts => "ledger",
            CardPart::Stamps => "stamps",
        };
        p.blocks.as_ref().map_or(FIRST_BLOCKS.contains(&word), |b| b.iter().any(|b| b.word == word))
    }
}

/// What there is to choose from, in the page's order: the ids of what the page shows. None of a block that is off the page.
pub fn card_choices(v: &View, part: CardPart) -> Vec<&'static str> {
    if !part.on_page(v.profile) {
        return Vec::new();
    }
    match part {
        CardPart::Facts => fact_values(v).into_iter().map(|f| f.0).collect(),
        CardPart::Stamps => marks(v).into_iter().map(|(m, _)| m.id).collect(),
    }
}

/// What is on the card, in the page's order: what its owner chose and the page still shows, or, while nothing was chosen, the
/// first lines of the Ledger and the newest stamps.
pub fn card_chosen(v: &View, part: CardPart) -> Vec<&'static str> {
    let all = card_choices(v, part);
    match (part.chosen(v.profile), part) {
        (Some(chosen), _) => all.into_iter().filter(|id| chosen.iter().any(|c| c == id)).take(part.most()).collect(),
        (None, CardPart::Facts) => all.into_iter().take(part.most()).collect(),
        (None, CardPart::Stamps) => all[all.len().saturating_sub(part.most())..].to_vec(),
    }
}

/// The choice with one of them put on the card, or taken off where it is on it, as `card_choose` keeps it. None: the card has
/// as many as it has room for. What was chosen and is not on the page now stays chosen, after the ones that are.
pub fn card_toggled(v: &View, part: CardPart, id: &str) -> Option<Vec<String>> {
    let on = card_chosen(v, part);
    let adds = !on.contains(&id);
    if adds && on.len() >= part.most() {
        return None;
    }
    let all = card_choices(v, part);
    let kept = all.iter().filter(|a| if **a == id { adds } else { on.contains(a) }).map(|a| a.to_string());
    let away = part.chosen(v.profile).into_iter().flatten().filter(|c| !all.iter().any(|a| a == c)).cloned();
    Some(kept.chain(away).collect())
}
pub fn card_choose(p: &mut Profile, part: CardPart, ids: Vec<String>) {
    match part {
        CardPart::Facts => p.card_facts = Some(ids),
        CardPart::Stamps => p.card_stamps = Some(ids),
    }
}

/// The page's card.
pub fn card_of(v: &View) -> CardView {
    let (p, (theme, family)) = (v.profile, profile_look(v.profile));
    let (facts, stamps) = (card_chosen(v, CardPart::Facts), card_chosen(v, CardPart::Stamps));
    CardView {
        theme: theme.spec().id.to_string(),
        font: family.and_then(|f| FONT_FAMILIES.get(f)).map_or(String::new(), |f| f.id.to_string()),
        name: p.name.clone(),
        line: p.line.clone(),
        hand: v.parts.line.clone(),
        picture: v.parts.picture.clone(),
        facts: fact_values(v).into_iter().filter(|f| facts.contains(&f.0)).collect(),
        stamps: marks(v).into_iter().filter(|(m, _)| stamps.contains(&m.id)).map(|(m, month)| (m.id, month)).collect(),
        own: !v.visitor,
    }
}

// ---- its three sizes ----

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardSize {
    /// everything on it
    Large,
    /// the picture, the name, one line under it, small stamps
    Middle,
    /// a line of a list, in the look in use: a small picture, the name, the typed line
    #[default]
    Row,
}
impl CardSize {
    /// What goes where there is no room for all of it, the first of these first.
    fn leaves_out(self) -> &'static [&'static str] {
        match self {
            CardSize::Large => &["facts", "stamps", "line"],
            CardSize::Middle => &["stamps", "line"],
            CardSize::Row => &["line"],
        }
    }
}
/// The least room of a large card and of a middle one.
const LARGE: (f32, f32) = (900.0, 480.0);
const MIDDLE: (f32, f32) = (380.0, 200.0);

/// The size a card has in a room of w by h px.
pub fn card_size(w: i32, h: i32) -> CardSize {
    let holds = |(least_w, least_h): (f32, f32)| w >= ui_px(least_w) && h >= ui_px(least_h);
    if holds(LARGE) {
        CardSize::Large
    } else if holds(MIDDLE) {
        CardSize::Middle
    } else {
        CardSize::Row
    }
}
/// How high it is with everything on it, w px wide: the room to give it where there is enough. About 4 to 7 of the width for
/// a large one that has it all; and with little on it as high as one of its size is at the least.
pub fn card_height(v: &CardView, w: i32) -> i32 {
    height(v, w, false)
}
fn height(v: &CardView, w: i32, close: bool) -> i32 {
    let size = card_size(w, i32::MAX);
    in_look(v, size, w, || Plan::of(v, size, w, i32::MAX / 4, &[], close).h).max(least_h(size))
}
fn least_h(size: CardSize) -> i32 {
    ui_px(match size {
        CardSize::Large => LARGE.1,
        CardSize::Middle => MIDDLE.1,
        CardSize::Row => 0.0,
    })
}
/// The width and height of the widest large card with everything on it in a room of w by h px; where that would be a narrow one,
/// of one that is set closer.
pub fn card_fit(v: &CardView, w: i32, h: i32) -> (i32, i32) {
    let down = |least: i32, close: bool| (least.min(w)..=w).rev().step_by(ui_px(20.0) as usize).find_map(|w| Some((w, height(v, w, close))).filter(|(_, high)| *high <= h));
    let wide = |px: f32| ui_px(px);
    down(wide(1100.0), false).or_else(|| down(wide(LARGE.0), true)).unwrap_or((w.min(wide(LARGE.0)), h))
}

/// What came of it, in the canvas's pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardDrawn {
    pub size: CardSize,
    /// where words, numbers and marks are, and the frames of pictures
    pub words: Vec<Rect>,
    pub pictures: Vec<Rect>,
    /// what is on the card and had no room here
    pub left_out: Vec<&'static str>,
}

/// Draws the card in r, all of r: its edge is r's, what is on it in the middle from its head to its foot.
pub fn card_draw(c: &mut Canvas, r: Rect, v: &CardView) -> CardDrawn {
    let size = card_size(r.w, r.h);
    let mut out = CardDrawn { size, ..CardDrawn::default() };
    if rect_is_empty(r) {
        return out;
    }
    in_look(v, size, r.w, || {
        // (set closer before anything is left out)
        let order = size.leaves_out();
        let mut ways = (0..=order.len()).flat_map(|left| [(left, false), (left, true)]);
        let (left, plan) = loop {
            let Some((left, close)) = ways.next() else { break (order.len(), Plan::of(v, size, r.w, r.h, order, true)) };
            let plan = Plan::of(v, size, r.w, r.h, &order[..left], close);
            if plan.h <= r.h {
                break (left, plan);
            }
        };
        out.left_out = order[..left].iter().copied().filter(|part| has(v, size, part)).collect();
        edge(c, r, size);
        let clip = c.clip;
        c.clip = rect_intersect(clip, r);
        let y = r.y + ((r.h - plan.h) / 2).max(0);
        for p in &plan.pieces {
            piece(c, p, r.x, y, &mut out);
        }
        c.clip = clip;
    });
    out
}
fn has(v: &CardView, size: CardSize, part: &str) -> bool {
    match part {
        "facts" => !v.facts.is_empty(),
        "stamps" => !v.stamps.is_empty(),
        _ => !v.line.is_empty() || size == CardSize::Middle && v.hand.is_some(),
    }
}

/// `f` run in the card's own look, or for a row in the one in use. A large card wider than it is laid out for is one on a
/// denser screen: everything on it is larger alike.
fn in_look<R>(v: &CardView, size: CardSize, w: i32, f: impl FnOnce() -> R) -> R {
    if size == CardSize::Row {
        return f();
    }
    let k = if size == CardSize::Large { (w as f32 / ui_px(CARD_W as f32).max(1) as f32).max(1.0) } else { 1.0 };
    let theme = UiTheme::from_id(v.theme.as_bytes()).unwrap_or_default();
    ui_in_look(theme, font_family_find(v.font.as_bytes()), ui_dpi() * k, f)
}

/// The plate: a line round it and, where it is large, a finer one inside.
fn edge(c: &mut Canvas, r: Rect, size: CardSize) {
    let (radius, inset) = (ui_px(28.0), ui_px(12.0));
    if size == CardSize::Row {
        return;
    }
    ui_frame(c, r, radius, 255, true, 0);
    ui_frame(c, r, radius, 0, false, ui_stroke(ui_px(3.0)));
    if size == CardSize::Large {
        // (as far from the outer one at the corners as at the sides)
        let less = if spec().corners == Corners::Cut { inset * 7 / 12 } else { inset };
        ui_frame_exact(c, rect_inflate(r, -inset), (ui_frame_corner(radius) - less).max(0), 0, false, ui_stroke(ui_px(2.0)));
    }
}

// ---- a card planned ----

/// Something to be drawn, from the card's left edge and its first line down.
enum Piece<'a> {
    /// in a frame, the room inside it
    Picture(Rect, Rect, &'a Art),
    /// a name or what was typed: cut with "..." where it does not go, as a name is
    Text { at: Rect, face: FontFace, px: f32, lines: i32, text: &'a str, gray: u8 },
    /// the line by hand, `k` times its own size, in the box that ends with its tails, and its rule
    Hand { at: Rect, k: f32, rule: i32, ink: &'a Group },
    Rule(i32, i32, i32),
    Fact { at: Rect, px: f32, label: &'static str, value: String },
    Seal(Rect, &'static Seal),
}
struct Plan<'a> {
    pieces: Vec<Piece<'a>>,
    h: i32,
}
impl<'a> Plan<'a> {
    /// `close`: with less air, and the name smaller.
    fn of(v: &'a CardView, size: CardSize, w: i32, h: i32, without: &[&str], close: bool) -> Plan<'a> {
        match size {
            CardSize::Large => large(v, w, without, close),
            CardSize::Middle => middle(v, w, h, without, close),
            CardSize::Row => row(v, w, h, without, close),
        }
    }
}

/// A length in the look's whole units: every edge of a card in a theme that is drawn in them is on one.
fn whole(v: i32) -> i32 {
    v / ui_unit() * ui_unit()
}
/// The theme's two sizes of the page's text, at this density.
fn sizes() -> (f32, f32) {
    (spec().page_body * ui_dpi() / 300.0, spec().page_caption * ui_dpi() / 300.0)
}
fn line_h(f: FontFace, px: f32) -> i32 {
    font_ascent(f, px) + font_descent(f, px)
}
/// What a picture's frame keeps round it, and one of its sides: a well has two lines at its head and left and three at its
/// foot and right, with one more of white.
fn frame_air() -> (i32, i32) {
    if spec().relief == Relief::Bevel { (7 * ui_unit(), 3 * ui_unit()) } else { (2 * ui_px(8.0), ui_px(8.0)) }
}
/// The frame of a picture `inner` px each way.
fn plate(x: i32, y: i32, inner: i32, art: &Art) -> Piece<'_> {
    let (both, one) = frame_air();
    Piece::Picture(Rect::new(x, y, inner + both, inner + both), Rect::new(x + one, y + one, inner, inner), art)
}
/// The largest side a picture has in `room` px: a whole number of px for every cell of 32 or 64 of them, or of what it has.
fn picture_side(art: &Art, room: i32) -> i32 {
    let cells = if let Art::Pixels(g) = art { g.w.max(g.h) } else { 1 };
    let step = if cells <= 64 { (64 / cells.max(1)).max(1) * cells } else { cells };
    let step = if step <= room { step } else { cells };
    if step <= room { room / step * step } else { room.max(1) }
}

/// One of the things that stand under another beside the picture.
enum Word<'a> {
    Name { text: &'a str, px: f32, gray: u8 },
    Hand { ink: &'a Group, k: f32 },
    Line { text: &'a str, px: f32, lines: i32 },
    Seals { side: i32, of: Vec<&'static Seal> },
}
/// Between two small seals.
fn seal_gap() -> i32 {
    ui_px(12.0)
}
impl<'a> Word<'a> {
    /// The name, as large as it goes from `most` down to `least`; one that is missing is asked for on its owner's own.
    fn name(v: &'a CardView, f: FontFace, w: i32, most: f32, least: f32) -> Option<Word<'a>> {
        let (text, gray) = match v.name.as_str() {
            "" if v.own => (c_("profile", "Your name"), ui_gray(96)),
            "" => return None,
            name => (name, 0),
        };
        let fit = font_fit_px(f, most, least, text, w);
        Some(Word::Name { text, px: if fit > 0.0 { fit } else { least }, gray })
    }
    /// The line by hand, no wider than w.
    fn hand(v: &'a CardView, w: i32, k: f32) -> Option<Word<'a>> {
        let ink = v.hand.as_ref()?;
        Some(Word::Hand { ink, k: k.min(w as f32 / ink.w.max(1) as f32) })
    }
    /// The typed line on one line, as large as it goes down to `least`, or on two.
    fn line(v: &'a CardView, w: i32, most: f32, least: f32) -> Option<Word<'a>> {
        let (text, f) = (v.line.as_str(), FontFace::Regular);
        if text.is_empty() {
            return None;
        }
        let one = Some(font_fit_px(f, most, least, text, w)).filter(|px| *px > 0.0).map(|px| (px, 1));
        let two = || [most, least].into_iter().find(|px| ui_wraps_whole(f, *px, text, w)).map(|px| (px, 2));
        let (px, lines) = one.or_else(two).unwrap_or((least, 2));
        Some(Word::Line { text, px, lines })
    }
    /// As many of the stamps as go side by side in w, the newest of them.
    fn seals(v: &CardView, w: i32) -> Option<Word<'a>> {
        let all = seals(v);
        let n = all.len() as i32;
        let goes = |side: i32| n * (side + seal_gap()) - seal_gap() <= w;
        let side = ui_seal_side(ui_px(if goes(ui_seal_side(ui_px(75.0))) { 75.0 } else { 50.0 }));
        let n = n.min((w + seal_gap()) / (side + seal_gap())).max(0) as usize;
        (n > 0).then(|| Word::Seals { side, of: all[all.len() - n..].to_vec() })
    }
    /// How high it is; a name from the head of its capitals.
    fn h(&self, face: FontFace) -> i32 {
        match self {
            Word::Name { px, .. } => capital(face, *px) + font_descent(face, *px),
            Word::Hand { k, .. } => (HAND_H as f32 * k) as i32,
            Word::Line { px, lines, .. } => lines * line_h(FontFace::Regular, *px),
            Word::Seals { side, .. } => *side,
        }
    }
    /// What stands between it and the one over it.
    fn over(&self) -> i32 {
        match self {
            // (there is white over the small letters of a hand)
            Word::Name { .. } | Word::Hand { .. } => 0,
            Word::Line { .. } => ui_px(12.0),
            Word::Seals { .. } => ui_px(20.0),
        }
    }
    fn place(self, x: i32, y: i32, w: i32, face: FontFace, out: &mut Vec<Piece<'a>>) {
        let h = self.h(face);
        match self {
            Word::Name { text, px, gray } => {
                // (its box begins over its capitals, where the face's own height does)
                let top = y + capital(face, px) - font_ascent(face, px);
                out.push(Piece::Text { at: Rect::new(x, top, w, line_h(face, px)), face, px, lines: 1, text, gray });
            }
            Word::Hand { ink, k } => out.push(Piece::Hand { at: Rect::new(x, y, w, h), k, rule: y + (HAND_RULE as f32 * k) as i32, ink }),
            Word::Line { text, px, lines } => out.push(Piece::Text { at: Rect::new(x, y, w, h), face: FontFace::Regular, px, lines, text, gray: 0 }),
            Word::Seals { side, of } => {
                out.extend(of.into_iter().enumerate().map(|(i, seal)| Piece::Seal(Rect::new(x + i as i32 * (side + seal_gap()), y, side, side), seal)));
            }
        }
    }
}
fn seals(v: &CardView) -> Vec<&'static Seal> {
    v.stamps.iter().filter_map(|(id, _)| MARKS.iter().find(|m| m.id == *id)).map(|m| &m.seal).collect()
}
/// How high they are one under another.
fn stacked_h(words: &[Word], face: FontFace) -> i32 {
    words.iter().enumerate().map(|(i, w)| w.h(face) + if i > 0 { w.over() } else { 0 }).sum()
}
/// One under another from y in a room `room` px high: in its middle, or, `spread`, from its head to its foot.
fn stack<'a>(words: Vec<Word<'a>>, (x, y, w, room): (i32, i32, i32, i32), face: FontFace, spread: bool, out: &mut Vec<Piece<'a>>) {
    let (n, spare) = (words.len() as i32, (room - stacked_h(&words, face)).max(0));
    let (mut y, apart) = if spread && n > 1 { (y, spare / (n - 1)) } else { (y + spare / 2, 0) };
    for (i, word) in words.into_iter().enumerate() {
        let h = word.h(face);
        y += if i > 0 { word.over() + apart } else { 0 };
        word.place(x, y, w, face, out);
        y += h;
    }
}

/// Everything: the picture and the words beside it, over a rule, over the facts and the stamps.
fn large<'a>(v: &'a CardView, w: i32, without: &[&str], close: bool) -> Plan<'a> {
    let on = |part: &str| !without.contains(&part);
    let (w, k) = (whole(w), ui_dpi() / 300.0);
    let m = whole(if close { ui_px(40.0) } else { (w * 60 / CARD_W).clamp(ui_px(40.0), ui_px(60.0)) });
    let air = |px: f32| ui_px(if close { px / 2.0 } else { px });
    let (body, caption) = sizes();
    let mut pieces = Vec::new();
    let mut y = m;

    let (mut x, mut high) = (m, 0);
    if let Some(art) = &v.picture {
        let p = plate(m, y, picture_side(art, w * 4 / 15), art);
        if let Piece::Picture(r, ..) = &p {
            (x, high) = (whole(r.x + r.w + ui_px(48.0)), r.h);
        }
        pieces.push(p);
    }
    let room = w - m - x;
    let face = FontFace::Title;
    let words: Vec<Word> = [
        Word::name(v, face, room, gui_page_title_px().max(ui_px(92.0) as f32) * if close { 0.75 } else { 1.0 }, body),
        // (in a wide card larger than on the page, where it has half of that)
        Word::hand(v, room, if close { 0.75 } else { 1.3 } * k),
        Word::line(v, room, body, caption).filter(|_| on("line")),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !words.is_empty() || high > 0 {
        high = high.max(stacked_h(&words, face));
        let spread = words.len() == 3;
        stack(words, (x, y, room, high), face, spread, &mut pieces);
        y += high;
    }

    let facts: Vec<Fact> = if on("facts") { v.facts.iter().map(|(id, value)| Fact { label: ledger_label(id), value: fact_words(value), known: true }).collect() } else { Vec::new() };
    let seals = if on("stamps") { seals(v) } else { Vec::new() };
    if !facts.is_empty() || !seals.is_empty() {
        if y > m {
            y = whole(y + air(48.0));
            pieces.push(Piece::Rule(m, w - m, y));
            y += air(44.0);
        }
        // (two by two beside three facts; beside fewer, or alone, in one line)
        let (n, gap) = (seals.len() as i32, ui_px(20.0));
        let side = match spec().strokes {
            _ if close => ui_seal_side(ui_px(75.0)),
            Strokes::Whole => SEAL_CELLS * ui_unit(),
            _ => ui_seal_side((w * 125 / CARD_W).clamp(ui_px(75.0), ui_px(125.0))),
        };
        let across = if facts.len() == CARD_FACTS { n.min(2) } else { n };
        let down = if n > 0 { (n + across - 1) / across } else { 0 };
        let (sw, sh) = ((across * (side + gap) - gap).max(0), (down * (side + gap) - gap).max(0));
        let fw = w - 2 * m - if n > 0 { sw + ui_px(60.0) } else { 0 };
        let lines = facts.len() as i32;
        // (all of them at one size)
        let px = [body, caption].into_iter().find(|px| facts.iter().all(|f| ledger_line(f, *px, fw, false).is_some())).unwrap_or(ui_small_size());
        let least = if close { line_h(FontFace::Regular, px).min(ui_px(64.0)) } else { ui_px(64.0) };
        let pitch = if lines > 0 { (sh / lines).clamp(least, ui_px(84.0)) } else { 0 };
        let high = sh.max(lines * pitch);
        for (i, f) in facts.iter().enumerate() {
            let value = ledger_line(f, px, fw, false).and_then(|v| v.into_iter().next()).unwrap_or_else(|| f.value[0].clone());
            let at = Rect::new(m, y + (high - lines * pitch) / 2 + i as i32 * pitch, fw, pitch);
            pieces.push(Piece::Fact { at, px, label: f.label, value: value.trim_end_matches(',').to_string() });
        }
        let (left, top) = (if lines > 0 { w - m - sw } else { m }, y + (high - sh) / 2);
        for (i, seal) in seals.into_iter().enumerate() {
            let i = i as i32;
            pieces.push(Piece::Seal(Rect::new(left + i % across * (side + gap), top + i / across * (side + gap), side, side), seal));
        }
        y += high;
    }
    Plan { pieces, h: y + m }
}

/// The picture, the name, one line under it and the stamps, small: side by side, or in a narrow room one under another.
fn middle<'a>(v: &'a CardView, w: i32, h: i32, without: &[&str], close: bool) -> Plan<'a> {
    let on = |part: &str| !without.contains(&part);
    let (w, k) = (whole(w), ui_dpi() / 300.0);
    let m = whole(ui_px(28.0));
    let (inside, high) = (w - 2 * m, h - 2 * m);
    let (_, caption) = sizes();
    let face = FontFace::Title;
    let words = |room: i32| -> Vec<Word<'a>> {
        let line = Word::hand(v, room, 0.75 * k).or_else(|| Word::line(v, room, caption, ui_small_size()));
        [
            Word::name(v, face, room, if close { 0.5 } else { 0.75 } * gui_page_title_px(), ui_small_size()),
            line.filter(|_| on("line")),
            Word::seals(v, room).filter(|_| on("stamps")),
        ]
        .into_iter()
        .flatten()
        .collect()
    };
    let mut pieces = Vec::new();
    let Some(art) = &v.picture else {
        let words = words(inside);
        let high = stacked_h(&words, face);
        stack(words, (m, m, inside, high), face, false, &mut pieces);
        return Plan { pieces, h: high + 2 * m };
    };
    let both = frame_air().0;
    let side = |most: i32| picture_side(art, most.min(ui_px(272.0)) - both);
    if w < ui_px(560.0) {
        let (words, inner, gap) = (words(inside), side(inside * 2 / 3), ui_px(24.0));
        let (top, high) = (m + inner + both + gap, stacked_h(&words, face));
        if top + high + m <= h {
            pieces.push(plate(m, m, inner, art));
            stack(words, (m, top, inside, high), face, false, &mut pieces);
            return Plan { pieces, h: top + high + m };
        }
    }
    // (a smaller picture, before the name beside it is cut)
    let mut inner = side((inside * 2 / 5).min(high));
    let beside = |inner: i32| whole(m + inner + both + ui_px(32.0));
    let goes = |x: i32| v.name.is_empty() || font_fit_px(face, ui_small_size(), ui_small_size(), &v.name, w - m - x) > 0.0;
    while inner > ui_px(64.0) && !goes(beside(inner)) {
        inner = picture_side(art, inner - 1);
    }
    let x = beside(inner);
    let words = words(w - m - x);
    let high = (inner + both).max(stacked_h(&words, face));
    pieces.push(plate(m, m + (high - inner - both) / 2, inner, art));
    stack(words, (x, m, w - m - x, high), face, false, &mut pieces);
    Plan { pieces, h: high + 2 * m }
}

/// A line of a list: the picture, the name and the typed line under it.
fn row<'a>(v: &'a CardView, w: i32, h: i32, without: &[&str], close: bool) -> Plan<'a> {
    let (face, small, gap) = (FontFace::Bold, ui_small_size(), ui_px(24.0));
    let mut pieces = Vec::new();
    let (mut x, mut high) = (0, 0);
    if let Some(art) = &v.picture {
        let both = frame_air().0;
        let p = plate(0, 0, picture_side(art, h.min(ui_px(112.0)).min(w / 3) - both), art);
        if let Piece::Picture(r, ..) = &p {
            (x, high) = (r.w + gap, r.h);
        }
        pieces.push(p);
    }
    let words: Vec<Word> = [
        Word::name(v, face, w - x, if close { small } else { ui_text_size() }, small),
        // (one line of it: what does not go is cut)
        Word::line(v, w - x, small, small).filter(|_| !without.contains(&"line")).map(|l| if let Word::Line { text, px, .. } = l { Word::Line { text, px, lines: 1 } } else { l }),
    ]
    .into_iter()
    .flatten()
    .collect();
    let all = high.max(stacked_h(&words, face));
    if let Some(Piece::Picture(r, i, _)) = pieces.first_mut() {
        (r.y, i.y) = ((all - high) / 2, i.y + (all - high) / 2);
    }
    stack(words, (x, 0, w - x, all), face, false, &mut pieces);
    Plan { pieces, h: all }
}

/// Draws one, the card's left edge at dx and the first line of its plan at dy.
fn piece(c: &mut Canvas, p: &Piece, dx: i32, dy: i32, out: &mut CardDrawn) {
    let on = |r: Rect| Rect { x: r.x + dx, y: r.y + dy, ..r };
    match p {
        Piece::Picture(r, inside, art) => {
            let (r, inside) = (on(*r), on(*inside));
            match art {
                Art::Pixels(g) if g.w <= inside.w && g.h <= inside.h => cells(c, inside, g, 1),
                Art::Pixels(_) => art_shown(c, inside, art),
                // (as large as its frame, which is as large as the card)
                Art::Ink(g) => {
                    if let Some(p) = ink_picture(g, 4.0, inside.w, inside.h) {
                        lay_ink(c, &p, inside.x + (inside.w - p.w) / 2, inside.y + (inside.h - p.h) / 2);
                    }
                }
            }
            ui_picture_frame(c, r, 0, 0, ui_px(2.0));
            out.pictures.push(r);
        }
        Piece::Text { at, face, px, lines, text, gray } => {
            let at = on(*at);
            let (mut w, mut top, mut h) = (font_measure(*face, *px, text).min(at.w), at.y, at.h);
            if *lines > 1 {
                font_draw_wrapped_name(c, *face, *px, at, text, *lines, *gray);
                font_wrap_lines(*face, *px, text, at.w, Some(&mut w));
                w = w.min(at.w);
            } else if *face == FontFace::Title {
                // (its first letter on the edge everything else keeps, without the white a large letter has before it)
                font_draw_left_name(c, *face, *px, Rect { x: at.x - white_before(*face, *px, text), ..at }, text, *gray);
                let over = font_ascent(*face, *px) - capital(*face, *px);
                (top, h) = (top + over, h - over);
            } else {
                font_draw_left_name(c, *face, *px, at, text, *gray);
            }
            out.words.push(Rect::new(at.x, top, w, h));
        }
        Piece::Hand { at, k, rule, ink } => {
            let (at, rule) = (on(*at), rule + dy);
            if let Some(p) = ink_picture(ink, *k, at.w, at.h) {
                let y = at.y + at.h - p.h;
                lay_ink(c, &p, at.x, y);
                out.words.push(Rect::new(at.x, y, p.w, p.h));
            }
            ui_hline(c, at.x, at.x + at.w, rule, ui_px(2.0), 0);
        }
        Piece::Rule(x0, x1, y) => ui_hline(c, x0 + dx, x1 + dx, y + dy, ui_px(2.0), 0),
        Piece::Fact { at, px, label, value } => {
            let (at, f) = (on(*at), FontFace::Regular);
            let (asc, h) = (font_ascent(f, *px), line_h(f, *px));
            let y = at.y + (at.h - h) / 2;
            let lw = font_measure(f, *px, label);
            let w = font_measure(f, *px, value).min((at.w - lw - AIR).max(0));
            let x = at.x + at.w - w;
            font_draw_left(c, f, *px, Rect::new(at.x, y, at.w, h), label, 0);
            // (drawn as a label is: what is cut is heard of)
            font_draw_left(c, f, *px, Rect::new(x, y, w, h), value, 0);
            ui_leader(c, at.x + lw + AIR, x - AIR, y + asc);
            out.words.push(at);
        }
        Piece::Seal(r, seal) => {
            ui_seal(c, on(*r), seal);
            out.words.push(on(*r));
        }
    }
}

// ---- as a picture ----

/// The card as it is at its own size, as a PNG: what anybody else would see of it.
pub fn card_png(v: &CardView) -> Option<Vec<u8>> {
    let v = CardView { own: false, ..v.clone() };
    let c = ui_in_look(ui_theme(), None, 300.0, || {
        let (mut c, all) = (Canvas::default(), Rect::new(0, 0, CARD_W, card_height(&v, CARD_W)));
        if canvas_init(&mut c, all.w, all.h) != 0 {
            return None;
        }
        canvas_fill(&mut c, all, 255);
        card_draw(&mut c, all, &v);
        Some(c)
    })?;
    crate::pdfimport::encode_png(&BgPicture { w: c.w, h: c.h, ch: 1, px: c.px })
}
/// The folder of the data root it goes into: the owner's own pictures, which the computer sees and a page can have.
pub const CARD_FOLDER: &str = "photos";
/// Keeps it as a picture there, under a name of its own. One that is there already, the same to the last byte, is not kept
/// twice. False: it could not be written.
pub fn card_save(v: &CardView) -> bool {
    let Some(png) = card_png(v) else { return false };
    let (dir, mut stem) = (format!("{}/{CARD_FOLDER}", store_root()), String::new());
    // TRANSLATORS: the title of the sheet with the owner's calling card, the profile page folded to the size of a card, and
    // the name of the file when it is saved as a picture ("My card.png").
    export_safe_name(tr("My card"), &mut stem, 100);
    for n in 1..1000 {
        let path = if n == 1 { format!("{dir}/{stem}.png") } else { format!("{dir}/{stem} {n}.png") };
        if std::fs::symlink_metadata(&path).is_err() {
            return mkdir_p(&dir) == 0 && write_file_atomic(&path, &png) == 0;
        }
        if read_file_max(&path, png.len()).is_some_and(|b| b == png) {
            return true;
        }
    }
    false
}

// ---- as bytes ----

/// A card's bytes are at most this many (docs/FORMAT.md, The calling card).
pub const CARD_MAX_BYTES: usize = 16 << 10;
const MAGIC: &[u8; 4] = b"GCRD";
const VERSION: u8 = 1;
/// What a record is, its first byte; its length follows, and one this version does not know is passed over.
const R_THEME: u8 = 1;
const R_FONT: u8 = 2;
const R_NAME: u8 = 3;
const R_LINE: u8 = 4;
const R_FACT: u8 = 5;
const R_STAMP: u8 = 6;
const R_PIXELS: u8 = 7;
const R_INK: u8 = 8;
const R_HAND: u8 = 9;
/// The largest number a fact has: more is no count of anybody's.
const COUNT_MAX: u64 = 999_999_999_999;
/// How much further than on the page a line may be from the one that was drawn, a step at a time until the ink fits: 2 px at the
/// most. A drawing that would need more is given in pixels, so many each way.
const COARSER: [f32; 5] = [1.0, 2.0, 4.0, 6.0, 8.0];
const DRAWN_CELLS: i32 = 96;

fn put(out: &mut Vec<u8>, tag: u8, data: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
}
/// What a record takes beside its data.
const RECORD: usize = 3;
/// An id, its length before it.
fn put_id(id: &str) -> Vec<u8> {
    [&[id.len() as u8], id.as_bytes()].concat()
}

/// The card as bytes, for another device to draw, at most CARD_MAX_BYTES: ink that takes more is made of fewer points, and a
/// drawing that takes more still is given as pixels.
pub fn card_bytes(v: &CardView) -> Vec<u8> {
    let mut out = [&MAGIC[..], &[VERSION]].concat();
    let texts = [(R_THEME, v.theme.clone()), (R_FONT, v.font.clone()), (R_NAME, profile_text(&v.name, PROFILE_NAME_MAX)), (R_LINE, profile_text(&v.line, PROFILE_LINE_MAX))];
    texts.iter().filter(|(_, t)| !t.is_empty()).for_each(|(tag, t)| put(&mut out, *tag, t.as_bytes()));
    for (id, value) in v.facts.iter().take(CARD_FACTS) {
        put(&mut out, R_FACT, &[put_id(id), fact_bytes(value)].concat());
    }
    for (id, month) in v.stamps.iter().take(CARD_STAMPS) {
        put(&mut out, R_STAMP, &[put_id(id), month.map(Month::text).unwrap_or_default().into_bytes()].concat());
    }
    let room = CARD_MAX_BYTES - out.len() - 2 * RECORD;
    let drawn = if let Some(Art::Ink(g)) = &v.picture { Some(g) } else { None };
    let mut pixels = if let Some(Art::Pixels(g)) = &v.picture { pixel_bytes(g) } else { None };
    // (both as fine as they fit together; then the drawing as pixels; then the line as fine as it fits beside them)
    let both = |k: f32| Some((ink_bytes(v.hand.as_ref(), k)?, ink_bytes(drawn, k)?));
    let fits = |b: &(Vec<u8>, Vec<u8>), beside: usize| b.0.len() + b.1.len() + beside <= room;
    let beside = pixels.as_ref().map_or(0, Vec::len);
    let inks = COARSER.into_iter().find_map(|k| both(k).filter(|b| fits(b, beside))).or_else(|| {
        pixels = pixels.take().or_else(|| pixel_bytes(&drawn_pixels(drawn?)?));
        let beside = pixels.as_ref().map_or(0, Vec::len);
        COARSER.into_iter().find_map(|k| Some((ink_bytes(v.hand.as_ref(), k)?, Vec::new())).filter(|b| fits(b, beside)))
    });
    let (hand, ink) = inks.unwrap_or_default();
    [(R_PIXELS, pixels.unwrap_or_default()), (R_INK, ink), (R_HAND, hand)].iter().filter(|(_, b)| !b.is_empty()).for_each(|(tag, b)| put(&mut out, *tag, b));
    out
}

fn fact_bytes(value: &FactValue) -> Vec<u8> {
    match value {
        FactValue::Count(n) => (*n).min(COUNT_MAX).to_le_bytes().to_vec(),
        FactValue::Tool(t) => vec![*t as u8],
        FactValue::Mostly(m) => m.iter().take(MOSTLY_MAX).flat_map(|(k, share)| [INK_KINDS.iter().position(|x| x == k).unwrap_or(0) as u8, *share as u8]).collect(),
        FactValue::Since(m) => m.text().into_bytes(),
    }
}
/// The other way: by the id, whose value has one form.
fn fact_read(id: &str, b: &[u8]) -> Option<(&'static str, FactValue)> {
    let id = LEDGER_LINES.into_iter().find(|l| *l == id)?;
    let value = match id {
        "tool" => FactValue::Tool(Some(*b.first()? as i32).filter(|t| b.len() == 1 && *t < TOOL_COUNT as i32)?),
        "since" => FactValue::Since(Month::parse(std::str::from_utf8(b).ok()?)?),
        "mostly" => {
            let mut m: Vec<(InkKind, u32)> = Vec::new();
            for p in b.chunks(2) {
                let (kind, share) = (*INK_KINDS.get(p[0] as usize)?, *p.get(1)? as u32);
                if m.len() == MOSTLY_MAX || !(1..=100).contains(&share) || m.iter().any(|(k, _)| *k == kind) {
                    return None;
                }
                m.push((kind, share));
            }
            FactValue::Mostly(Some(m).filter(|m| !m.is_empty())?)
        }
        _ => FactValue::Count(Some(u64::from_le_bytes(b.try_into().ok()?)).filter(|n| *n <= COUNT_MAX)?),
    };
    Some((id, value))
}

/// Pixels: how many each way, then their values one after another, five bits each, the lowest first.
fn pixel_bytes(g: &PixGrid) -> Option<Vec<u8>> {
    let mut out = vec![u8::try_from(g.w).ok()?, u8::try_from(g.h).ok()?];
    let (mut bits, mut n) = (0u32, 0);
    for v in &g.cells {
        bits |= (*v as u32 & 31) << n;
        n += 5;
        while n >= 8 {
            out.push(bits as u8);
            (bits, n) = (bits >> 8, n - 8);
        }
    }
    if n > 0 {
        out.push(bits as u8);
    }
    Some(out)
}
fn pixel_read(b: &[u8]) -> Option<PixGrid> {
    let (w, h, b) = (*b.first()? as i32, *b.get(1)? as i32, b.get(2..)?);
    let all = PIX_MIN..=PIX_MAX;
    if !all.contains(&w) || !all.contains(&h) || b.len() != (w as usize * h as usize * 5).div_ceil(8) {
        return None;
    }
    let mut g = PixGrid::new(w, h);
    for (i, cell) in g.cells.iter_mut().enumerate() {
        let (at, n) = (i * 5 / 8, i * 5 % 8);
        *cell = ((u16::from_le_bytes([b[at], b.get(at + 1).copied().unwrap_or(0)]) >> n) & 31) as u8;
        if *cell > PIX_WHITE {
            return None;
        }
    }
    Some(g)
}
/// A drawing as pixels in the grays pixel art has.
fn drawn_pixels(g: &Group) -> Option<PixGrid> {
    let p = ink_picture(g, 1.0, DRAWN_CELLS, DRAWN_CELLS)?;
    let mut to = PixGrid::new(DRAWN_CELLS, DRAWN_CELLS);
    let (x0, y0) = ((DRAWN_CELLS - p.w) / 2, (DRAWN_CELLS - p.h) / 2);
    for y in 0..p.h {
        for x in 0..p.w {
            to.cells[((y + y0) * DRAWN_CELLS + x + x0) as usize] = (255 - p.px[(y * p.stride + x) as usize] + 8) / 17;
        }
    }
    Some(to)
}

/// Ink: its width and height, the pens it was drawn with (the tool, the stroke's three bytes and its settings), and each stroke:
/// which pen, its seed, how many points, and they: how far each is from the one before, in quarters of a px, how hard and how
/// tilted the pen was, and how long after. No ink: no bytes. None: it is none that can be told so.
fn ink_bytes(g: Option<&Group>, k: f32) -> Option<Vec<u8>> {
    let Some(g) = g else { return Some(Vec::new()) };
    let g = ink_thinned_by(g.clone(), k);
    let mut out = Vec::new();
    for side in [g.w, g.h] {
        out.extend_from_slice(&(Some(side).filter(|s| (1..=INK_SIDE).contains(s))? as u16).to_le_bytes());
    }
    let (mut pens, mut strokes): (Vec<Vec<u8>>, Vec<u8>) = (Vec::new(), Vec::new());
    for s in g.strokes.iter().filter(|s| !s.pts.is_empty()) {
        let mut pen = vec![u8::try_from(s.tool.0).ok()?, s.ext[0], s.ext[1], s.ext[2]];
        (0..ToolParams::COUNT).for_each(|i| pen.extend_from_slice(&s.params.get(i).to_le_bytes()));
        let at = pens.iter().position(|p| *p == pen).unwrap_or(pens.len());
        if at == pens.len() {
            pens.push(pen);
        }
        strokes.push(u8::try_from(at).ok()?);
        strokes.extend_from_slice(&s.seed.to_le_bytes());
        put_number(&mut strokes, s.pts.len() as u32);
        let (mut x, mut y, mut t) = (0, 0, s.pts[0].t_ms);
        for p in &s.pts {
            let to = |v: f32| (v * 4.0).round().clamp(-(INK_FAR as f32), INK_FAR as f32) as i32;
            let lean = |v: f32| (v.round().clamp(-90.0, 90.0) as i8) as u8;
            put_number(&mut strokes, folded(to(p.x) - x));
            put_number(&mut strokes, folded(to(p.y) - y));
            strokes.extend_from_slice(&[(p.pressure.clamp(0.0, 1.0) * 255.0).round() as u8, lean(p.tilt_x), lean(p.tilt_y)]);
            put_number(&mut strokes, p.t_ms.wrapping_sub(t));
            (x, y, t) = (to(p.x), to(p.y), p.t_ms);
        }
    }
    out.push(u8::try_from(pens.len()).ok()?);
    pens.into_iter().for_each(|p| out.extend(p));
    out.extend(strokes);
    Some(out)
}
/// The longest side ink on a card may have, and the furthest a point may be from its corner, in quarters of a px.
const INK_SIDE: i32 = 2048;
const INK_FAR: i32 = 1 << 17;
/// A pen's bytes.
const PEN: usize = 4 + 4 * ToolParams::COUNT;

/// A number, seven bits a byte, the lowest first, the highest bit set where another follows; and one that may be under zero
/// as one that is not.
fn put_number(out: &mut Vec<u8>, mut v: u32) {
    while v >= 128 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}
fn folded(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

/// Bytes read from the first one on, never past the last.
struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = b;
        Some(a)
    }
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn two(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn four(&mut self) -> Option<[u8; 4]> {
        self.take(4)?.try_into().ok()
    }
    fn number(&mut self) -> Option<u32> {
        let mut v = 0u64;
        for i in 0..5 {
            let b = self.byte()?;
            v |= (b as u64 & 127) << (7 * i);
            if b < 128 {
                return u32::try_from(v).ok();
            }
        }
        None
    }
    fn step(&mut self) -> Option<i32> {
        self.number().map(|v| (v >> 1) as i32 ^ -((v & 1) as i32))
    }
    /// An id and what is after it.
    fn id(mut self) -> Option<(&'a str, &'a [u8])> {
        let n = self.byte()? as usize;
        let id = std::str::from_utf8(self.take(n)?).ok()?;
        Some((id, self.0))
    }
}

/// Ink read. None: it does not read. Some(None): it has a pen this version does not.
fn ink_read(b: &[u8]) -> Option<Option<Group>> {
    let mut b = Bytes(b);
    let mut side = || b.two().map(i32::from).filter(|s| (1..=INK_SIDE).contains(s));
    let (w, h) = (side()?, side()?);
    let n = b.byte()?;
    let pens = (0..n).map(|_| b.take(PEN)).collect::<Option<Vec<_>>>()?;
    let mut strokes = Vec::new();
    while !b.0.is_empty() {
        let pen = pens.get(b.byte()? as usize)?;
        let mut params = ToolParams::default();
        pen[4..].chunks_exact(4).enumerate().for_each(|(i, v)| *params.get_mut(i) = f32::from_le_bytes([v[0], v[1], v[2], v[3]]));
        let mut s = stroke_new(ToolKind(pen[0] as i32), &params, u32::from_le_bytes(b.four()?));
        s.ext = [pen[1], pen[2], pen[3]];
        let n = b.number()?;
        if n == 0 {
            return None;
        }
        let (mut x, mut y, mut t) = (0i32, 0i32, 0u32);
        // (a count that is not true ends with the bytes: each point has six of them and more)
        for _ in 0..n {
            let mut to = |from: i32| b.step().and_then(|d| from.checked_add(d)).filter(|v| (-INK_FAR..=INK_FAR).contains(v));
            (x, y) = (to(x)?, to(y)?);
            let how = b.take(3)?;
            t = t.wrapping_add(b.number()?);
            s.pts.push(PenSample { x: x as f32 / 4.0, y: y as f32 / 4.0, pressure: how[0] as f32 / 255.0, tilt_x: how[1] as i8 as f32, tilt_y: how[2] as i8 as f32, t_ms: t });
        }
        strokes.push(s);
    }
    // (and from here it is held to all that a sticker's file is: its settings, its strokes, its work to draw)
    let ink = strokes.len();
    let g = Group { w, h, strokes, box_: Rect::new(0, 0, w, h), ink, ..Group::default() };
    match sticker_bytes(&g).and_then(|b| sticker_parse(&b)) {
        Ok(g) => Some(Some(g)),
        Err(StickerErr::NewerPen) => Some(None),
        Err(_) => None,
    }
}

/// A card from the bytes of one. None: they are none this version can read. What it does not know in one that it can (a record, a
/// fact, a stamp, a pen) is left out, and so is a value that is none.
pub fn card_read(b: &[u8]) -> Option<CardView> {
    if b.len() > CARD_MAX_BYTES {
        return None;
    }
    let mut b = Bytes(b);
    if b.take(MAGIC.len())? != MAGIC || b.byte()? != VERSION {
        return None;
    }
    let mut v = CardView::default();
    while !b.0.is_empty() {
        let (tag, n) = (b.byte()?, b.two()?);
        let data = b.take(n as usize)?;
        let text = || std::str::from_utf8(data).ok();
        match tag {
            R_THEME => v.theme = word(text()?)?,
            R_FONT => v.font = word(text()?)?,
            R_NAME => v.name = profile_text(text()?, PROFILE_NAME_MAX),
            R_LINE => v.line = profile_text(text()?, PROFILE_LINE_MAX),
            R_FACT => {
                let (id, value) = Bytes(data).id()?;
                if let Some(f) = fact_read(id, value).filter(|f| v.facts.len() < CARD_FACTS && v.facts.iter().all(|o| o.0 != f.0)) {
                    v.facts.push(f);
                }
            }
            R_STAMP => {
                let (id, month) = Bytes(data).id()?;
                let month = std::str::from_utf8(month).ok().and_then(Month::parse);
                if let Some(m) = MARKS.iter().find(|m| m.id == id).filter(|m| v.stamps.len() < CARD_STAMPS && v.stamps.iter().all(|o| o.0 != m.id)) {
                    v.stamps.push((m.id, month));
                }
            }
            R_PIXELS => v.picture = Some(Art::Pixels(pixel_read(data)?)),
            R_INK => v.picture = ink_read(data)?.map(Art::Ink),
            R_HAND => v.hand = ink_read(data)?,
            _ => {}
        }
    }
    // (drawing all of it costs no more than the page's own ink may)
    let picture = if let Some(Art::Ink(g)) = &v.picture { ink_cost(g) } else { 0.0 };
    (picture + v.hand.as_ref().map_or(0.0, ink_cost) <= PROFILE_COST_MAX).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profileview::tests::full;

    /// A page to make a card of, in a theme.
    fn page(theme: UiTheme) -> (Profile, ProfileParts) {
        let (mut p, parts) = full();
        p.theme = theme.spec().id.into();
        (p, parts)
    }
    fn view<'a>(p: &'a Profile, parts: &'a ProfileParts, visitor: bool) -> View<'a> {
        View { profile: p, parts, covers: &p.covers, counting: false, books: None, visitor, shown_w: 1760 }
    }
    fn draw(v: &CardView, w: i32, h: i32) -> (Canvas, CardDrawn) {
        assert_eq!(font_init(), 0);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, w + 40, h + 40), 0);
        let d = card_draw(&mut c, Rect::new(20, 20, w, h), v);
        (c, d)
    }
    /// A hand's writing: `n` letters, each a loop of points as a pen gives them, five ms apart.
    fn writing(n: i32, w: i32, h: i32) -> Group {
        let mut params = ToolParams::default();
        tool_params_default(TOOL_BALLPOINT, &mut params);
        let mut strokes = Vec::new();
        let mut t = 0;
        for i in 0..n {
            let mut s = stroke_new(TOOL_BALLPOINT, &params, 77 + i as u32);
            let (x, y) = (12.0 + (w - 40) as f32 * i as f32 / n as f32, h as f32 * 0.6);
            for k in 0..60 {
                let a = k as f32 / 9.0;
                let at = PenSample { x: x + k as f32 / 4.0 + 7.0 * a.sin(), y: y - (h as f32 * 0.3) * a.cos(), pressure: 0.4 + 0.3 * (a / 2.0).sin(), tilt_x: 20.0 + a, tilt_y: -31.0, t_ms: t };
                stroke_append(&mut s, &at, 300.0);
                t += 5;
            }
            strokes.push(s);
            t += 90;
        }
        Group { w, h, ink: strokes.len(), strokes, box_: Rect::new(0, 0, w, h), ..Group::default() }
    }
    fn months(v: &CardView) -> Vec<&str> {
        v.stamps.iter().map(|s| s.0).collect()
    }
    fn facts(v: &CardView) -> Vec<&str> {
        v.facts.iter().map(|f| f.0).collect()
    }

    // The card says what the page says and nothing else: the first lines of its Ledger and its newest stamps, or what was chosen
    // of what the page shows now.
    #[test]
    fn a_card_has_what_the_page_shows() {
        let (mut p, parts) = page(UiTheme::Classic);
        let of = |p: &Profile| card_of(&view(p, &parts, true));
        let v = of(&p);
        assert_eq!((facts(&v), months(&v)), (vec!["tool", "strokes", "pages"], vec!["marked-up", "typed-note", "kilometer", "every-pen"]));
        assert_eq!((v.theme.as_str(), v.name.as_str(), v.line.as_str()), ("classic", "Wren Halloway", "Notes, maps and small machines."));
        assert!(v.hand.is_some() && v.picture.is_some() && !v.own && card_of(&view(&p, &parts, false)).own);
        // hidden on the page, it is not on the card, chosen or not
        p.hide = vec!["strokes".into()];
        assert_eq!(facts(&of(&p)), ["tool", "pages", "notebooks"]);
        p.card_facts = Some(["since", "strokes", "later-one", "tool"].map(String::from).to_vec());
        p.card_stamps = Some(vec!["drawings".into(), "walked-home".into()]);
        assert_eq!((facts(&of(&p)), months(&of(&p))), (vec!["tool", "since"], vec!["drawings"]));
        // one more, one less; what is not here now stays chosen
        let toggled = |p: &Profile, part: CardPart, id: &str| card_toggled(&view(p, &parts, false), part, id);
        assert_eq!(toggled(&p, CardPart::Facts, "pages").unwrap(), ["tool", "pages", "since", "strokes", "later-one"]);
        assert_eq!(toggled(&p, CardPart::Facts, "tool").unwrap(), ["since", "strokes", "later-one"]);
        assert_eq!(toggled(&p, CardPart::Stamps, "drawings").unwrap(), ["walked-home"]);
        // three facts and four stamps, and from nothing chosen on
        p = page(UiTheme::Classic).0;
        assert_eq!((toggled(&p, CardPart::Facts, "since"), toggled(&p, CardPart::Stamps, "drawings")), (None, None));
        assert_eq!(toggled(&p, CardPart::Facts, "pages").unwrap(), ["tool", "strokes"]);
        assert_eq!(toggled(&p, CardPart::Stamps, "every-pen").unwrap(), ["marked-up", "typed-note", "kilometer"]);
        (p.card_facts, p.card_stamps) = (Some(Vec::new()), Some(Vec::new()));
        assert!(of(&p).facts.is_empty() && of(&p).stamps.is_empty());
        // a block that is off the page is off the card
        p = page(UiTheme::Classic).0;
        p.blocks = Some(vec![BlockLine { word: "stamps".into(), choices: String::new() }]);
        assert_eq!((facts(&of(&p)).len(), months(&of(&p)).len()), (0, 4));
        p.blocks = None;
        assert_eq!((facts(&of(&p)).len(), months(&of(&p)).len()), (3, 4));
        assert!(card_of(&view(&Profile::default(), &ProfileParts::default(), true)).is_empty());
    }

    /// Every way for parts of a card to be missing.
    fn some_of(v: &CardView) -> Vec<CardView> {
        (0..64)
            .map(|k| {
                let mut v = v.clone();
                (k & 1 != 0).then(|| v.name.clear());
                (k & 2 != 0).then(|| v.line.clear());
                (k & 4 != 0).then(|| v.hand = None);
                (k & 8 != 0).then(|| v.picture = None);
                (k & 16 != 0).then(|| v.facts.clear());
                (k & 32 != 0).then(|| v.stamps.truncate(2));
                v
            })
            .collect()
    }

    // In every theme, at every width there is, whatever is on it: all of it inside its edge, no word cut or on another, and no
    // hole where a part is missing.
    #[test]
    fn a_card_has_no_hole_and_nothing_on_anything() {
        assert_eq!(font_init(), 0);
        for theme in UiTheme::ALL {
            let (p, parts) = page(theme);
            let all = card_of(&view(&p, &parts, true));
            for dpi in [300.0, 227.0] {
                ui_init(dpi);
                for w in [412, 468, 560, 760, 900, 1010, 1320, 1572, 1700, 2540] {
                    let whole = card_height(&all, w);
                    for v in some_of(&all) {
                        let h = card_height(&v, w);
                        let at = format!("{theme:?} {w} by {h} at {dpi}, {} {} {} {} {} {}", v.name, v.line, v.hand.is_some(), v.picture.is_some(), v.facts.len(), v.stamps.len());
                        // (without a picture the words are larger, and a small one has the typed line where no other is)
                        assert!(h <= whole || v.picture.is_none() || card_size(w, h) != CardSize::Large, "{at}: higher than with all of it");
                        let mut d = CardDrawn::default();
                        let cut = crate::font::font_cut_texts(|| d = draw(&v, w, h).1);
                        assert!(cut.is_empty(), "{at}: {cut:?}");
                        assert_eq!(card_size(w, h), card_size(w, i32::MAX), "{at}");
                        assert!(d.left_out.is_empty(), "{at}: {:?}", d.left_out);
                        let r = Rect::new(20, 20, w, h);
                        let things: Vec<Rect> = d.words.iter().chain(&d.pictures).copied().collect();
                        for (i, a) in things.iter().enumerate() {
                            assert!(rect_contains_rect(rect_inflate(r, -ui_px(20.0)), *a), "{at}: {a:?}");
                            assert!(things[..i].iter().all(|b| rect_intersect(*a, *b).h.min(rect_intersect(*a, *b).w) <= ui_px(4.0)), "{at}: {a:?} is on another");
                        }
                        if things.is_empty() {
                            continue;
                        }
                        // (from its edge to the first of them, from one to the next, and from the last to its edge; one with so
                        // little on it that it is higher than that has it in its middle)
                        let mut rows: Vec<(i32, i32)> = things.iter().map(|r| (r.y, r.y + r.h)).collect();
                        rows.push((r.y + r.h, r.y + r.h));
                        rows.sort_unstable();
                        let (mut foot, k) = (r.y, (w as f32 / ui_px(CARD_W as f32) as f32).max(1.0));
                        let ends = (rows[0].0 - r.y, r.y + r.h - things.iter().map(|r| r.y + r.h).max().unwrap());
                        let least = h == least_h(card_size(w, h));
                        assert!(!least || (ends.0 - ends.1).abs() <= ui_px(40.0), "{at}: {ends:?}");
                        for (top, bottom) in rows {
                            assert!(least && (foot == r.y || top == r.y + r.h) || (top - foot) as f32 <= ui_px(130.0) as f32 * k, "{at}: nothing from {foot} to {top}");
                            foot = foot.max(bottom);
                        }
                    }
                }
            }
        }
        ui_init(300.0);
    }

    // It is its owner's, whatever theme is in use where it is shown; a row is the reader's.
    #[test]
    fn a_card_looks_as_its_owner_has_it() {
        assert_eq!(font_init(), 0);
        let was = ui_theme();
        for theme in UiTheme::ALL {
            let (p, parts) = page(theme);
            let v = card_of(&view(&p, &parts, true));
            let sizes = [(1572, 880), (900, 400), (700, 120)];
            let here = |other: UiTheme| {
                ui_set_theme(other);
                sizes.map(|(w, h)| draw(&v, w, h))
            };
            let first = here(UiTheme::Gothic);
            assert_eq!(first.each_ref().map(|d| d.1.size), [CardSize::Large, CardSize::Middle, CardSize::Row]);
            for other in [UiTheme::Classic, UiTheme::Retro] {
                let now = here(other);
                assert!(now[0].0.px == first[0].0.px && now[1].0.px == first[1].0.px, "{theme:?} in {other:?}");
                assert!(now[2].0.px != first[2].0.px, "{theme:?} in {other:?}: a row");
                assert_eq!(ui_theme(), other);
            }
        }
        // (a look this version does not have is the first one's)
        let (p, parts) = page(UiTheme::Gothic);
        let v = card_of(&view(&p, &parts, true));
        let later = CardView { theme: "later-one".into(), font: "later-font".into(), ..v.clone() };
        assert!(draw(&later, 1572, 880).0.px == draw(&v, 1572, 880).0.px);
        ui_set_theme(was);
    }

    // With less room the facts go, then the stamps, then the typed line; and none of it is on it and then not and then again.
    #[test]
    fn a_card_leaves_out_one_thing_after_another() {
        assert_eq!(font_init(), 0);
        for theme in UiTheme::ALL {
            let (p, parts) = page(theme);
            let v = card_of(&view(&p, &parts, true));
            for (w, size) in [(1572, CardSize::Large), (1010, CardSize::Large), (760, CardSize::Middle), (420, CardSize::Middle), (420, CardSize::Row)] {
                let from = if size == CardSize::Row { 199 } else { card_height(&v, w) };
                let mut before = 0;
                for h in (40..=from).rev().step_by(9) {
                    if card_size(w, h) != size {
                        break;
                    }
                    let d = draw(&v, w, h).1;
                    assert_eq!(d.left_out[..], size.leaves_out()[..d.left_out.len()], "{theme:?} {w} by {h}");
                    assert!(d.left_out.len() >= before, "{theme:?} {w} by {h}: {:?} after {before}", d.left_out);
                    before = d.left_out.len();
                }
                assert!(before > 0, "{theme:?} {w} {size:?}");
            }
            // (nothing there is too small, or no room at all)
            for (w, h) in [(1, 1), (0, 0), (20, 300), (300, 9), (3000, 20)] {
                draw(&v, w, h);
            }
        }
    }

    // Before anything goes it is set closer: as wide as a room lets it be with all of it on it, and in a list's place of 300 px
    // the stamps stay beside a name in smaller letters, which is whole beside a smaller picture.
    #[test]
    fn a_card_is_set_closer_before_anything_goes() {
        assert_eq!(font_init(), 0);
        for theme in UiTheme::ALL {
            let (p, parts) = page(theme);
            let v = card_of(&view(&p, &parts, true));
            assert_eq!(card_fit(&v, 1572, 2000), (1572, card_height(&v, 1572)), "{theme:?}");
            for (w, h) in [(1572, 700), (1120, 640), (1120, 570), (1044, 700)] {
                let (cw, ch) = card_fit(&v, w, h);
                let d = draw(&v, cw, ch).1;
                assert!(cw <= w && ch <= h && cw >= 900 && d.size == CardSize::Large && d.left_out.is_empty(), "{theme:?} {w} by {h}: {cw} by {ch} {:?}", d.left_out);
            }
            for w in [440, 560, 760, 899, 1200] {
                let d = draw(&v, w, 300).1;
                assert!(d.size == CardSize::Middle && d.left_out.is_empty(), "{theme:?} {w}: {:?}", d.left_out);
                for close in [false, true] {
                    let whole = |p: &Piece| !matches!(p, Piece::Text { at, face: FontFace::Title, px, text, .. } if font_measure(FontFace::Title, *px, text) > at.w);
                    assert!(in_look(&v, d.size, w, || Plan::of(&v, d.size, w, 300, &[], close).pieces.iter().all(whole)), "{theme:?} {w}: the name");
                }
            }
        }
    }

    // A name that is missing is asked for on its owner's own card and nowhere else.
    #[test]
    fn a_missing_name_is_its_owners_to_see() {
        assert_eq!(font_init(), 0);
        let (p, parts) = (Profile::default(), ProfileParts::default());
        for (w, h) in [(1572, 500), (700, 220), (700, 100)] {
            assert_eq!(draw(&card_of(&view(&p, &parts, false)), w, h).1.words.len(), 1);
            assert_eq!(draw(&card_of(&view(&p, &parts, true)), w, h).1.words.len(), 0);
        }
    }

    fn same(a: &CardView, b: &CardView) {
        assert_eq!((&a.theme, &a.font, &a.name, &a.line), (&b.theme, &b.font, &b.name, &b.line));
        assert_eq!((&a.facts, &a.stamps), (&b.facts, &b.stamps));
    }
    fn points(g: &Group) -> usize {
        g.strokes.iter().map(|s| s.pts.len()).sum()
    }

    // A card read from its bytes is the card: its texts, facts and stamps to the letter, its pixels to the cell, its ink to a
    // quarter of a pixel, drawn alike.
    #[test]
    fn a_card_reads_back_as_it_was_given() {
        assert_eq!(font_init(), 0);
        for theme in UiTheme::ALL {
            let (mut p, mut parts) = page(theme);
            parts.line = Some(ink_thinned(writing(18, 612, 104)));
            p.card_facts = Some(["tool", "mostly", "since"].map(String::from).to_vec());
            let v = card_of(&view(&p, &parts, false));
            let b = card_bytes(&v);
            let r = card_read(&b).unwrap();
            same(&v, &r);
            assert!(!r.own && b.len() < CARD_MAX_BYTES / 2, "{} bytes", b.len());
            let (Some(Art::Pixels(g)), Some(Art::Pixels(o))) = (&r.picture, &v.picture) else { panic!("no pixels") };
            assert_eq!(g, o);
            let (g, o) = (r.hand.as_ref().unwrap(), v.hand.as_ref().unwrap());
            // (thinned once more, for its bytes: nothing of the points left is far from where it was)
            assert!((g.w, g.h, g.strokes.len()) == (o.w, o.h, o.strokes.len()) && points(g) * 10 >= points(o) * 7, "{} of {}", points(g), points(o));
            for (a, b) in g.strokes.iter().zip(&o.strokes) {
                assert_eq!((a.tool, a.seed, a.ext, a.params.size_max_mm), (b.tool, b.seed, b.ext, b.params.size_max_mm));
                let (a, b) = (a.pts.last().unwrap(), b.pts.last().unwrap());
                assert!((a.x - b.x).abs() <= 0.126 && (a.y - b.y).abs() <= 0.126 && (a.pressure - b.pressure).abs() < 0.003);
            }
            // and what comes of it is given again the same
            assert!(card_bytes(&r) == card_bytes(&card_read(&card_bytes(&r)).unwrap()));
            let size = |v: &CardView| draw(v, 1572, card_height(v, 1572)).1;
            assert_eq!(size(&r), size(&CardView { own: false, ..v }));
        }
        // nothing at all is a card too
        assert!(card_read(&card_bytes(&CardView::default())).unwrap().is_empty());
        assert_eq!(card_bytes(&CardView::default()).len(), 5);
    }

    // However much ink there is, the card is within its size: drawn a little coarser, then a drawing as pixels, and a line that
    // is more than any card holds not at all.
    #[test]
    fn a_card_is_never_too_large() {
        assert_eq!(font_init(), 0);
        let base = CardView { theme: "classic".into(), name: "\u{304b}".repeat(24), line: "\u{304b}".repeat(60), ..CardView::default() };
        let card = |hand: Option<Group>, picture: Option<Art>| {
            let b = card_bytes(&CardView { hand, picture, ..base.clone() });
            assert!(b.len() <= CARD_MAX_BYTES, "{}", b.len());
            card_read(&b).unwrap()
        };
        let pixels = PixGrid { w: 128, h: 128, cells: (0..128 * 128).map(|i| (i % 17) as u8).collect() };
        // the largest pixels there are, and a line beside them
        let r = card(Some(writing(24, 612, 104)), Some(Art::Pixels(pixels.clone())));
        assert!(matches!(&r.picture, Some(Art::Pixels(g)) if *g == pixels) && r.hand.as_ref().is_some_and(|g| g.strokes.len() == 24));
        // a drawing of a few thousand points: ink still, in fewer
        let drawing = writing(70, 384, 384);
        let r = card(Some(writing(20, 612, 104)), Some(Art::Ink(drawing.clone())));
        let Some(Art::Ink(g)) = &r.picture else { panic!("no ink: {:?}", r.picture.is_some()) };
        assert!(g.strokes.len() == 70 && points(g) < points(&drawing) && r.hand.is_some(), "{} of {}", points(g), points(&drawing));
        // one of far more: as pixels, dark where it is dark
        let r = card(Some(writing(20, 612, 104)), Some(Art::Ink(writing(900, 384, 384))));
        assert!(matches!(&r.picture, Some(Art::Pixels(g)) if g.w == DRAWN_CELLS && g.count() > 200) && r.hand.is_some());
        let r = card(Some(writing(1500, 612, 104)), None);
        assert!(r.hand.is_none() && r.name.chars().count() == 24);
        // (a drawing larger than any screen is not ink a card can have, but it can be seen)
        let r = card(None, Some(Art::Ink(Group { w: 2300, h: 1200, box_: Rect::new(0, 0, 2300, 1200), ..writing(20, 2300, 1200) })));
        assert!(matches!(&r.picture, Some(Art::Pixels(_))));
    }

    // Bytes a stranger made: cut anywhere, changed anywhere, lengths and numbers that are not true. Nothing panics, nothing is
    // drawn past its card, and what is read can be given again.
    #[test]
    fn a_strangers_bytes_are_held_to_the_rules() {
        assert_eq!(font_init(), 0);
        let (p, mut parts) = page(UiTheme::Classic);
        parts.line = Some(ink_thinned(writing(5, 612, 104)));
        let pixels = card_bytes(&card_of(&view(&p, &parts, true)));
        parts.picture = Some(Art::Ink(ink_thinned(writing(6, 384, 384))));
        let ink = card_bytes(&card_of(&view(&p, &parts, true)));
        let mut seed = 0x5EED_u32;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % n.max(1)
        };
        let mut read = 0;
        for b in [&pixels, &ink] {
            assert!(card_read(b).is_some());
            // (cut at the end of a record it is a card with less on it)
            let whole = (0..b.len()).filter(|n| card_read(&b[..*n]).is_some()).count();
            assert!(whole < 20, "{whole}");
            for i in 0..6000 {
                let mut b = b.clone();
                for _ in 0..1 + next(3) {
                    let at = if i % 3 == 0 { next(120.min(b.len())) } else { next(b.len()) };
                    b[at] = if next(4) == 0 { [0, 1, 127, 128, 255][next(5)] } else { next(256) as u8 };
                }
                match next(5) {
                    0 => b.truncate(next(b.len())),
                    1 => b.extend((0..next(40)).map(|k| (k * 37) as u8)),
                    2 => {
                        let (at, n) = (next(b.len()), next(20));
                        b.drain(at..(at + n).min(b.len()));
                    }
                    _ => {}
                }
                let Some(v) = card_read(&b) else { continue };
                read += 1;
                assert!(v.facts.len() <= CARD_FACTS && v.stamps.len() <= CARD_STAMPS && v.name.chars().count() <= PROFILE_NAME_MAX);
                if read % 25 == 0 {
                    for (w, h) in [(1572, 880), (600, 260), (500, 90)] {
                        draw(&v, w, h);
                    }
                    assert!(card_read(&card_bytes(&v)).is_some());
                }
            }
        }
        assert!(read > 500, "{read}");
        // a later version's card, another file, one byte too many
        let mut later = pixels.clone();
        later[4] = 2;
        for b in [&later[..], b"", b"GCRD", b"QPG1\x01", &vec![b'x'; CARD_MAX_BYTES + 1], &[&pixels[..], &[0]].concat()] {
            assert!(card_read(b).is_none());
        }
    }

    // What a later version put into a card this one can read is passed over: a record, a fact, a stamp, a pen; and one that says
    // the same thing twice says it once.
    #[test]
    fn what_is_not_known_is_left_out() {
        let head = [&MAGIC[..], &[VERSION]].concat();
        let with = |records: &[(u8, Vec<u8>)]| {
            let mut b = head.clone();
            records.iter().for_each(|(tag, d)| put(&mut b, *tag, d));
            card_read(&b)
        };
        let fact = |id: &str, v: &[u8]| (R_FACT, [put_id(id), v.to_vec()].concat());
        let count = |n: u64| n.to_le_bytes();
        let v = with(&[
            (R_NAME, "Ana".into()),
            (200, vec![1, 2, 3]),
            fact("miles", &count(5)),
            fact("pages", &count(12)),
            fact("pages", &count(13)),
            fact("strokes", &count(u64::MAX)),
            fact("mostly", &[0, 61, 1, 22]),
            fact("tool", &[250]),
            fact("since", b"2025-13"),
            (R_STAMP, put_id("walked-home")),
            (R_STAMP, [put_id("drawings"), b"2026-02".to_vec()].concat()),
            (R_STAMP, [put_id("pages-100"), b"soon".to_vec()].concat()),
        ])
        .unwrap();
        assert_eq!(v.name, "Ana");
        assert_eq!(v.facts, [("pages", FactValue::Count(12)), ("mostly", FactValue::Mostly(vec![(INK_KINDS[0], 61), (INK_KINDS[1], 22)]))]);
        assert_eq!(v.stamps, [("drawings", Some(Month { y: 2026, m: 2 })), ("pages-100", None)]);
        // a pen of a later version: the card without what it drew
        let mut ink = ink_bytes(Some(&writing(1, 612, 104)), 1.0).unwrap();
        assert!(with(&[(R_HAND, ink.clone())]).unwrap().hand.is_some());
        ink[5] = 200;
        assert!(with(&[(R_NAME, "Ana".into()), (R_HAND, ink.clone())]).is_some_and(|v| v.hand.is_none() && v.name == "Ana"));
        // settings no pen has; pixels of a size there is none of, or too few of them, or a value that is none
        ink[5] = TOOL_BALLPOINT.0 as u8;
        ink[9..13].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(with(&[(R_HAND, ink)]).is_none_or(|v| v.hand.is_none_or(|g| g.strokes[0].params.size_min_mm.is_finite())));
        for bad in [vec![200, 8], vec![8, 8, 0, 0], vec![0, 0], [vec![8, 8], vec![255; 40]].concat(), vec![]] {
            assert!(with(&[(R_PIXELS, bad)]).is_none());
        }
        assert!(with(&[(R_PIXELS, [vec![8, 8], vec![0; 40]].concat())]).unwrap().picture.is_some());
        assert!(with(&[(R_THEME, b"../x".to_vec())]).is_none() && with(&[(R_NAME, vec![255, 254])]).is_none());
    }

    // Saved as a picture it is what anybody else would see, once however often it is asked for, and never in another's place.
    #[test]
    fn a_card_is_saved_as_a_picture() {
        let root = crate::profilefile::tests::root("card-png");
        assert_eq!(font_init(), 0);
        let (p, parts) = page(UiTheme::Classic);
        let v = card_of(&view(&p, &parts, false));
        let names = || {
            let mut v: Vec<String> = std::fs::read_dir(format!("{root}/{CARD_FOLDER}")).map(|d| d.flatten().map(|e| e.file_name().into_string().unwrap()).collect()).unwrap_or_default();
            v.sort();
            v
        };
        crate::util::FAIL_WRITE_AT.with(|c| c.set(1));
        assert!(!card_save(&v) && names().is_empty());
        crate::util::FAIL_WRITE_AT.with(|c| c.set(0));
        assert!(card_save(&v) && card_save(&v));
        assert_eq!(names(), ["My card.png"]);
        let png = std::fs::read(format!("{root}/{CARD_FOLDER}/My card.png")).unwrap();
        assert_eq!((&png[..4], &png[16..20]), (&b"\x89PNG"[..], &(CARD_W as u32).to_be_bytes()[..]));
        assert!(card_save(&CardView { name: String::new(), ..v.clone() }) && card_save(&v));
        assert_eq!(names(), ["My card 2.png", "My card.png"]);
        assert_eq!(std::fs::read(format!("{root}/{CARD_FOLDER}/My card.png")).unwrap(), png);
        // (a missing name is not asked of whoever looks at a picture)
        let none = CardView { name: String::new(), ..v };
        assert!(card_png(&none) == card_png(&CardView { own: false, ..none.clone() }));
        std::fs::remove_dir_all(root).unwrap();
    }
}
