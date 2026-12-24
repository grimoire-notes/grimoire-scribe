//! profileview.rs: the profile page drawn (issue #659; docs/DESIGN.md, The profile page): the table of its blocks, and
//! `profile_draw`, the one function that lays a page out and draws it.
//!
//! - The page looks as its owner has it, whoever looks at it and on whatever device: layout and drawing happen in one
//!   `ui_in_look`, on a canvas of PAGE_W by PAGE_H at 300 dpi. What is not the page's (the header, a button) is drawn by
//!   the screen, outside.
//! - A block is one row of BLOCKS: how many rows it takes, what it says while it is empty, how it is drawn. Nothing else
//!   in the program knows a block by its word. Every block is a heading in small capitals over a line, then what it holds,
//!   with no frame round it: a frame is a picture's.
//! - How many rows a block wants comes from what it holds and its width, never from a theme's letters, so that a page is
//!   arranged alike in every theme (profilelayout.rs).
//! - It is a quiet page. Nothing on it counts up to something, compares, or shows what is not there: a mark is shown once
//!   it was earned and never before.

use crate::globalui::gui_page_title_px;
use crate::prelude::*;
use crate::profilefile::*;
use crate::profilelayout::*;
use crate::theme::{Grays, Relief, Strokes};
use std::rc::Rc;

/// The page's papers, by their ids in profile.ini; the first is the one a page has until another is chosen.
pub const PAPERS: [&str; 4] = ["blank", "dots", "ruled", "graph"];
/// The blocks of a page nobody has arranged yet.
pub const FIRST_BLOCKS: [&str; 3] = ["ledger", "stamps", "shelf"];

/// What is drawn: the profile, its pictures, and who looks.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub profile: &'a Profile,
    pub parts: &'a ProfileParts,
    /// the titles on the shelf as they are now (`profile_covers`)
    pub covers: &'a [String; PROFILE_COVERS],
    /// the first count is running: there are no numbers yet
    pub counting: bool,
    /// how many notebooks there are, known before anything is counted
    pub books: Option<u64>,
    /// somebody else's look at it: a block with nothing in it is not there
    pub visitor: bool,
    /// how wide it is shown: PAGE_W, or less on a screen without the room
    pub shown_w: i32,
}

/// What came of it, in the canvas's pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageDrawn {
    /// the masthead (MASTHEAD) and the blocks by their words, in the page's order
    pub blocks: Vec<(String, Rect)>,
    /// the blocks there was no room for
    pub left_off: Vec<String>,
    /// where words, numbers, marks and handwriting are: nothing may lie on them
    pub words: Vec<Rect>,
    /// frames with their pictures
    pub pictures: Vec<Rect>,
    /// the stickers, by their files' numbers, and the ones that found no free place
    pub stickers: Vec<(usize, Rect)>,
    pub lost: Vec<usize>,
    /// where the page asks its owner for something, by the block it is in: the empty plate, "Your name", a block that says
    /// what to choose
    pub asks: Vec<(String, Rect)>,
    /// how high the capitals of a heading stand over its base line, HEAD_BASE down its block
    pub caps: i32,
}
pub const MASTHEAD: &str = "masthead";

/// The look a page is drawn in: its owner's theme and font, or while none was chosen for it the ones in use here. A theme
/// this version does not know is drawn as the first one, as settings.ini's is; a font it lacks is the theme's own, and so
/// is a font file of the owner's own, which nobody else has.
pub fn profile_look(p: &Profile) -> (UiTheme, Option<usize>) {
    if p.theme.is_empty() {
        return (ui_theme(), if font_own() { None } else { font_theme_family(ui_theme()) });
    }
    (UiTheme::from_id(p.theme.as_bytes()).unwrap_or_default(), font_family_find(p.font.as_bytes()))
}

/// The marks a page can hold: their ids in profile.ini, their names, and the picture in each one's seal.
pub struct Mark {
    pub id: &'static str,
    pub name: &'static str,
    pub seal: Seal,
}
pub static MARKS: [Mark; 9] = [
    Mark {
        id: "first-notebook",
        // TRANSLATORS: the marks on the profile page, each under a small round seal, a month under it ("Mar 2025"). Something
        // the owner did once and keeps; plain words, no praise. 288 px at 34 to 40 px on one line: 16 letters at the most.
        name: nc_("mark", "First notebook"),
        seal: [
            ".............", "..#########..", "..#.#.....#..", "..#.#.....#..", "..#.#.###.#..", "..#.#.....#..", "..#.#.###.#..",
            "..#.#.....#..", "..#.#.....#..", "..#.#.....#..", "..#.#.....#..", "..#########..", ".............",
        ],
    },
    Mark {
        id: "pages-100",
        name: nc_("mark", "A hundred pages"),
        seal: [
            ".............", ".............", ".............", "..#..###.###.", ".##..#.#.#.#.", "..#..#.#.#.#.", "..#..#.#.#.#.",
            "..#..#.#.#.#.", "..#..#.#.#.#.", ".###.###.###.", ".............", ".............", ".............",
        ],
    },
    Mark {
        id: "pages-1000",
        name: nc_("mark", "A thousand pages"),
        seal: [
            ".............", ".....######..", ".....#....#..", "...######.#..", "...#....#.#..", ".######.#.#..", ".#....#.#.#..",
            ".#.##.#.###..", ".#....#.#....", ".#.##.###....", ".#....#......", ".######......", ".............",
        ],
    },
    Mark {
        id: "drawings",
        // TRANSLATORS: as "First notebook": five pages of drawings, more or less (the count is an estimate).
        name: nc_("mark", "First drawings"),
        seal: [
            ".............", "..........#..", ".........###.", "........##.##", ".......##.##.", "......##.##..", ".....##.##...",
            "....##.##....", "...##.##.....", "...####......", "..####.......", "..##.........", ".............",
        ],
    },
    Mark {
        id: "pixel-art",
        name: nc_("mark", "First pixel art"),
        seal: [
            ".............", "......#......", ".....###.....", "....##.##....", "...##...##...", "..##..#..##..", ".##..###..##.",
            "..##..#..##..", "...##...##...", "....##.##....", ".....###.....", "......#......", ".............",
        ],
    },
    Mark {
        id: "marked-up",
        // TRANSLATORS: as "First notebook": the first page of a document (a PDF, a book) that was written on.
        name: nc_("mark", "First markup"),
        seal: [
            ".............", "..#######....", "..#.....##...", "..#.....###..", "..#.###...#..", "..#.......#..", "..#.#####.#..",
            "..#.#####.#..", "..#.......#..", "..#.####..#..", "..#.......#..", "..#########..", ".............",
        ],
    },
    Mark {
        id: "typed-note",
        name: nc_("mark", "First typed note"),
        seal: [
            ".............", ".............", ".###########.", ".#.........#.", ".#.#.#.#.#.#.", ".#.........#.", ".#.#.#.#.#.#.",
            ".#.........#.", ".#..#####..#.", ".#.........#.", ".###########.", ".............", ".............",
        ],
    },
    Mark {
        id: "kilometer",
        // TRANSLATORS: as "First notebook": all the ink ever written, laid end to end, is a kilometer long.
        name: nc_("mark", "Kilometer of ink"),
        seal: [
            ".............", "......#......", "......#......", ".....###.....", ".....###.....", "....#####....", "...#######...",
            "...#######...", "..##.######..", "..##.######..", "..###.#####..", "...##..###...", "....#####....",
        ],
    },
    Mark {
        id: "every-pen",
        // TRANSLATORS: as "First notebook": every pen in the tool picker has been used.
        name: nc_("mark", "Every pen"),
        seal: [
            ".............", "..#...#...#..", ".###.###.###.", ".#.#.#.#.#.#.", ".#.#.#.#.#.#.", ".#.#.#.#.#.#.", ".#.#.#.#.#.#.",
            ".#.#.#.#.#.#.", ".###.###.###.", ".#.#.#.#.#.#.", ".#.#.#.#.#.#.", ".###.###.###.", ".............",
        ],
    },
];

/// A block of the page.
struct Block {
    word: &'static str,
    /// its heading, drawn in capitals
    name: &'static str,
    /// the rows it takes, the heading's among them
    least: i32,
    most: i32,
    /// how many it gives up at a time
    step: i32,
    /// how many rows what it holds would fill at a width; 0: it holds nothing
    rows: fn(&View, i32) -> i32,
    /// what it says to its owner while it holds nothing; "" where it is not drawn then
    empty: &'static str,
    draw: fn(&mut Draw, Rect),
}
static BLOCKS: [Block; 5] = [
    Block {
        word: "ledger",
        // TRANSLATORS: the headings of the profile page's blocks, drawn in capitals over a line. This one is over the list
        // of what the ink adds up to (strokes, pages, notebooks): a book of accounts. About 20 letters.
        name: nc_("profile", "Ledger"),
        least: 4,
        most: 9,
        step: 1,
        rows: ledger_rows,
        empty: "",
        draw: ledger_draw,
    },
    Block {
        word: "stamps",
        // TRANSLATORS: a heading of the profile page: the marks earned (First notebook, A hundred pages), each a seal like a
        // stamp in a passport.
        name: nc_("profile", "Stamps"),
        least: 5,
        most: 9,
        step: SEAL_PITCH / ROW,
        rows: stamps_rows,
        // TRANSLATORS: under "Stamps" on one's own profile page while no mark was earned yet.
        empty: nc_("profile", "None yet."),
        draw: stamps_draw,
    },
    Block {
        word: "featured",
        // TRANSLATORS: a heading of the profile page: one to three pages or drawings the owner chose to show.
        name: nc_("profile", "Featured"),
        least: 6,
        most: 8,
        step: 1,
        rows: featured_rows,
        // TRANSLATORS: under "Featured" on one's own profile page while nothing is chosen. 620 px at 34 to 40 px, two lines.
        empty: nc_("profile", "Choose a page or a drawing."),
        draw: featured_draw,
    },
    Block {
        word: "shelf",
        // TRANSLATORS: a heading of the profile page: a bookshelf, one to four notebooks shown as plain covers with titles.
        name: nc_("profile", "Shelf"),
        least: 7,
        most: 7,
        step: 1,
        rows: shelf_rows,
        // TRANSLATORS: under "Shelf" on one's own profile page while no notebook is chosen. 620 px at 34 to 40 px, two lines.
        empty: nc_("profile", "Choose notebooks to show."),
        draw: shelf_draw,
    },
    Block {
        word: "note",
        // TRANSLATORS: a heading of the profile page: a few lines of the owner's handwriting.
        name: nc_("profile", "A note"),
        least: *NOTE_ROWS.start(),
        most: *NOTE_ROWS.end(),
        step: 1,
        rows: note_rows,
        // TRANSLATORS: under "A note" on one's own profile page while it is empty. 620 px at 34 to 40 px, two lines.
        empty: nc_("profile", "Write a few lines."),
        draw: note_draw,
    },
];
fn block(word: &str) -> Option<&'static Block> {
    BLOCKS.iter().find(|b| b.word == word)
}

/// Between a label and what stands beside it, and between two things side by side.
pub(crate) const AIR: i32 = 16;
const BETWEEN: i32 = 40;
/// A heading's line in its row, which the line under the owner's hand keeps to where the two stand side by side.
const RULE: i32 = 48;
/// And the line its letters stand on.
pub const HEAD_BASE: i32 = 34;
/// Under a heading's row, before what the block holds.
const UNDER: i32 = 16;

/// The drawing under way.
struct Draw<'a> {
    c: &'a mut Canvas,
    v: &'a View<'a>,
    words: Vec<Rect>,
    /// frames and what is in them, which the paper stays out of too
    pictures: Vec<Rect>,
    asks: Vec<(String, Rect)>,
    body: f32,
    caption: f32,
}

/// Draws the page on c, which is PAGE_W by PAGE_H, in its owner's look, and says where everything came to lie.
pub fn profile_draw(c: &mut Canvas, v: &View) -> PageDrawn {
    let (theme, family) = profile_look(v.profile);
    ui_in_look(theme, family, 300.0, || page(c, v))
}

/// The size of the page's text: the theme's. In the simulator GRIMOIRE_SIM_PAGE_BODY is another, for a picture to compare
/// it with (docs/SIM.md); there is no setting for it.
fn body_px() -> f32 {
    #[cfg(feature = "sim")]
    if let Some(px) = std::env::var("GRIMOIRE_SIM_PAGE_BODY").ok().and_then(|s| s.parse().ok()).filter(|px| (30.0..=60.0).contains(px)) {
        return px;
    }
    spec().page_body
}

/// Where the page's blocks go in its layout: the ones that are there, and their places.
fn plan(v: &View) -> (Vec<&'static Block>, Solved) {
    // the blocks that are there, in the page's order: known here, and with something to show or to say to this reader
    let words: Vec<&str> = match &v.profile.blocks {
        Some(b) => b.iter().map(|b| b.word.as_str()).collect(),
        None => FIRST_BLOCKS.to_vec(),
    };
    let there: Vec<&'static Block> = words.iter().filter_map(|w| block(w)).filter(|b| (b.rows)(v, PAGE_W) > 0 || !v.visitor && !b.empty.is_empty()).collect();
    let solved = page_solve(page_layout(&v.profile.layout), there.len(), |i, w| {
        let b = there[i];
        match (b.rows)(v, w) {
            // (an empty one keeps the place it will need)
            0 => Need { least: b.least, want: b.least, step: 1 },
            // (and none takes more than it fills)
            n => Need { least: b.least.min(n), want: n.min(b.most), step: b.step },
        }
    });
    (there, solved)
}
/// The words of the blocks the page has no room for, without drawing it.
pub fn profile_left_off(v: &View) -> Vec<String> {
    let (there, solved) = plan(v);
    solved.left_off.iter().map(|i| there[*i].word.to_string()).collect()
}
/// Where the masthead and the blocks go, without drawing them: a layout shown small.
pub fn profile_places(v: &View) -> Vec<(&'static str, Rect)> {
    let (there, solved) = plan(v);
    [(MASTHEAD, solved.masthead)].into_iter().chain(solved.places.into_iter().map(|(i, r)| (there[i].word, r))).collect()
}
/// The blocks a page can have, by their words, each with its heading: what there is to add to it.
pub fn profile_blocks() -> impl Iterator<Item = (&'static str, &'static str)> {
    BLOCKS.iter().map(|b| (b.word, c_("profile", b.name)))
}

/// The page, in the look in use.
fn page(c: &mut Canvas, v: &View) -> PageDrawn {
    let sheet = Rect::new(0, 0, PAGE_W, PAGE_H);
    canvas_fill(c, sheet, 255);
    let (there, solved) = plan(v);
    let mut d = Draw { c, v, words: Vec::new(), pictures: Vec::new(), asks: Vec::new(), body: body_px(), caption: spec().page_caption };
    let mut out = PageDrawn {
        left_off: solved.left_off.iter().map(|i| there[*i].word.to_string()).collect(),
        caps: capital(FontFace::Caps, spec().page_caption),
        ..PageDrawn::default()
    };
    d.masthead(solved.masthead, solved.stacked);
    out.blocks.push((MASTHEAD.to_string(), solved.masthead));
    for (i, r) in solved.places {
        let b = there[i];
        d.heading(r, c_("profile", b.name));
        if (b.rows)(v, r.w) > 0 {
            (b.draw)(&mut d, r);
        } else {
            d.quiet(r, c_("profile", b.empty));
            // (the marks come by themselves: "None yet." asks for nothing)
            if b.word != "stamps" {
                d.asks.push((b.word.to_string(), r));
            }
        }
        out.blocks.push((b.word.to_string(), r));
    }
    let stickers = d.stickers(&mut out);
    d.paper(&out);
    let line = d.line();
    ui_frame(d.c, sheet, ui_px(spec().surface_corner), 0, false, line);
    for (ink, (_, r)) in stickers.iter().zip(&out.stickers) {
        lay_sticker(d.c, ink, *r);
    }
    (out.words, out.pictures, out.asks) = (d.words, d.pictures, d.asks);
    out
}

/// A count with its thousands apart: 128,400.
fn count_text(n: u64) -> String {
    let s = n.to_string();
    // TRANSLATORS: what stands between the thousands of a number ("128,400"): a comma, a point or a (no-break) space.
    let sep = c_("thousands", ",");
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        // (four figures stand together where the mark is a space)
        if i > 0 && (s.len() - i) % 3 == 0 && !(s.len() == 4 && sep.trim().is_empty()) {
            out.push_str(sep);
        }
        out.push(ch);
    }
    out
}

/// "March 2025", or short, "Mar 2025".
fn month_text(m: Month, short: bool) -> String {
    // TRANSLATORS: a month and its year on the profile page, "March 2025" or "Mar 2025": %s the month's name, %d the year.
    // "%2$d %1$s" puts the year first.
    cformat!(c_("month and year", "%s %d"), month_label(m.m as u32, short), m.y)
}

/// Things side by side, `between` px apart: how many of at least `least` px go in w, and how wide each then is.
fn across(w: i32, least: i32, between: i32) -> (i32, i32) {
    let n = ((w + between) / (least + between)).max(1);
    (n, (w - (n - 1) * between) / n / 4 * 4)
}

/// The rows that `px` of content fill under a heading.
fn rows_of(px: i32) -> i32 {
    (ROW + UNDER + px + ROW - 1) / ROW
}

/// The size of an ink drawing on the page, `scale` times its own or as much smaller as w by h is.
fn ink_scale(g: &Group, scale: f32, w: i32, h: i32) -> f32 {
    (w as f32 / g.w.max(1) as f32).min(h as f32 / g.h.max(1) as f32).min(scale)
}
fn ink_size(g: &Group, k: f32) -> (i32, i32) {
    (((g.w as f32 * k) as i32).max(1), ((g.h as f32 * k) as i32).max(1))
}

/// The ink drawn last, by all it was drawn from: a page is drawn again after every change of it, and most change none of its
/// ink. As many as a page and its sheets have, the ones not asked for the longest at the head.
const INKS_MAX: usize = 24;
thread_local!(static INKS: std::cell::RefCell<Vec<(u64, Rc<Canvas>)>> = const { std::cell::RefCell::new(Vec::new()) });
/// The screen goes: so do they.
pub fn ink_pictures_forget() {
    INKS.with(|inks| inks.borrow_mut().clear());
}
/// All that an ink drawing's pixels come from, as a number.
fn ink_key(g: &Group, scale: f32, w: i32, h: i32) -> u64 {
    let mut key = 0xcbf2_9ce4_8422_2325u64;
    let mut put = |v: u32| key = (key.rotate_left(5) ^ v as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
    [g.w as u32, g.h as u32, scale.to_bits(), w as u32, h as u32, ink_edges() as u32, gray_ink() as u32].into_iter().for_each(&mut put);
    for s in &g.strokes {
        [s.tool.0 as u32, s.seed, u32::from_le_bytes([s.ext[0], s.ext[1], s.ext[2], 0]), s.pts.len() as u32].into_iter().for_each(&mut put);
        (0..ToolParams::COUNT).for_each(|i| put(s.params.get(i).to_bits()));
        for p in &s.pts {
            [p.x, p.y, p.pressure, p.tilt_x, p.tilt_y].into_iter().for_each(|v| put(v.to_bits()));
            put(p.t_ms);
        }
    }
    key
}
/// An ink drawing as a picture `scale` times its own size, no larger than w by h.
pub(crate) fn ink_picture(g: &Group, scale: f32, w: i32, h: i32) -> Option<Rc<Canvas>> {
    let key = ink_key(g, scale, w, h);
    let had = INKS.with(|inks| {
        let mut inks = inks.borrow_mut();
        let at = inks.iter().position(|i| i.0 == key)?;
        let i = inks.remove(at);
        inks.push(i);
        inks.last().map(|i| i.1.clone())
    });
    had.or_else(|| {
        let made = Rc::new(ink_drawn(g, scale, w, h)?);
        INKS.with(|inks| {
            let mut inks = inks.borrow_mut();
            if inks.len() == INKS_MAX {
                inks.remove(0);
            }
            inks.push((key, made.clone()));
        });
        Some(made)
    })
}
fn ink_drawn(g: &Group, scale: f32, w: i32, h: i32) -> Option<Canvas> {
    // (a page of the largest screens at most, or it is no drawing of ours)
    if g.w <= 0 || g.h <= 0 || g.w as i64 * g.h as i64 > 8 << 20 || w <= 0 || h <= 0 {
        return None;
    }
    let k = ink_scale(g, scale, w, h);
    // (its strokes were drawn at the page's density, which is this one. Larger, they are drawn larger; smaller, it is the
    // picture that is made smaller, so that a thin line stays)
    let (fw, fh) = if k > 1.0 { ink_size(g, k) } else { (g.w, g.h) };
    let mut p = page_new(fw, fh, PAPER_BLANK);
    p.strokes = if k > 1.0 { group_at(g, Spot { dx: 0.0, dy: 0.0, scale: k }) } else { g.strokes.clone() };
    let mut full = Canvas::default();
    if canvas_init(&mut full, fw, fh) != 0 {
        return None;
    }
    page_render(&mut full, &p, Rect::new(0, 0, fw, fh), 300.0);
    if k >= 1.0 {
        return Some(full);
    }
    let mut small = Canvas::default();
    let (sw, sh) = ink_size(g, k);
    if canvas_init(&mut small, sw, sh) != 0 {
        return None;
    }
    canvas_downsample_keep_lines(&mut small, &full, 0.6);
    Some(small)
}
/// A drawing on a screen's own canvas, in the look in use there: in the middle of r, or at its left on its foot (a line of
/// handwriting), at its size on the page where that goes, or smaller.
pub fn ink_shown(c: &mut Canvas, r: Rect, g: &Group, line: bool) {
    if let Some(p) = ink_picture(g, 1.0, r.w, r.h) {
        let (x, y) = if line { (r.x, r.y + r.h - p.h) } else { (r.x + (r.w - p.w) / 2, r.y + (r.h - p.h) / 2) };
        lay_ink(c, &p, x, y);
    }
}
/// A picture of the page on a screen's own canvas, in the middle of r: every cell of its pixels as large as the next, or,
/// where r has fewer px than it has cells, all of them made smaller together.
pub fn art_shown(c: &mut Canvas, r: Rect, art: &Art) {
    let g = match art {
        Art::Ink(g) => return ink_shown(c, r, g, false),
        Art::Pixels(g) => g,
    };
    if g.w <= r.w && g.h <= r.h {
        return cells(c, r, g, 1);
    }
    let mut whole = Canvas::default();
    if r.w > 0 && r.h > 0 && canvas_init(&mut whole, g.w, g.h) == 0 {
        cells(&mut whole, Rect::new(0, 0, g.w, g.h), g, 1);
        canvas_blit_fit(c, &whole, r);
    }
}
thread_local!(static FACE: std::cell::RefCell<Option<(i32, Option<Canvas>)>> = const { std::cell::RefCell::new(None) });
/// The owner's picture in r, a square, for the button that opens the page, over what `under` draws. False: there is none, and
/// nothing is drawn. It is read and drawn once, and then again only after another one was kept.
pub fn profile_face(c: &mut Canvas, r: Rect, under: impl FnOnce(&mut Canvas)) -> bool {
    FACE.with(|face| {
        let mut face = face.borrow_mut();
        if face.as_ref().is_none_or(|(side, _)| *side != r.w) {
            let made = profile_picture().and_then(|art| {
                let (mut small, all) = (Canvas::default(), Rect::new(0, 0, r.w, r.h));
                if canvas_init(&mut small, r.w, r.h) != 0 {
                    return None;
                }
                canvas_fill(&mut small, all, 255);
                art_shown(&mut small, all, &art);
                Some(small)
            });
            *face = Some((r.w, made));
        }
        let Some((_, Some(small))) = face.as_ref() else { return false };
        under(c);
        lay_ink(c, small, r.x, r.y);
        true
    })
}
/// Another picture is kept, or none.
pub(crate) fn profile_face_forget() {
    FACE.with(|face| *face.borrow_mut() = None);
}
/// Pixels in the middle of r, at a whole number of the canvas's a cell, or of `unit` of them where there is room for one.
pub(crate) fn cells(c: &mut Canvas, r: Rect, g: &PixGrid, unit: i32) {
    let cell = (r.w / g.w).min(r.h / g.h).max(1);
    let cell = if cell > unit { cell / unit * unit } else { cell };
    let (x, y) = (r.x + (r.w - cell * g.w) / 2, r.y + (r.h - cell * g.h) / 2);
    for (i, &v) in g.cells.iter().enumerate().filter(|(_, v)| **v != 0) {
        let (gx, gy) = (i as i32 % g.w, i as i32 / g.w);
        let gray = if v >= PIX_WHITE { 255 } else { 255 - 17 * v };
        canvas_fill(c, Rect::new(x + gx * cell, y + gy * cell, cell, cell), gray);
    }
}
/// The height an ink drawing has at a width no larger than w.
fn ink_height(g: &Group, w: i32) -> i32 {
    if g.w <= w {
        g.h
    } else {
        (g.h as i64 * w as i64 / g.w.max(1) as i64) as i32
    }
}

/// Lays ink on what is there: its dark parts, never its white ground.
pub(crate) fn lay_ink(c: &mut Canvas, ink: &Canvas, x: i32, y: i32) {
    let at = rect_intersect(Rect::new(x, y, ink.w, ink.h), c.clip);
    for py in at.y..at.y + at.h {
        for px in at.x..at.x + at.w {
            let v = ink.px[((py - y) * ink.stride + px - x) as usize];
            let p = &mut c.px[(py * c.stride + px) as usize];
            *p = (*p).min(v);
        }
    }
}

/// The room the line by hand has: this much over its rule, and under it what a tail needs and the typed line leaves; and the
/// narrowest it is in any layout, where a line of its own size fits in all of them. The line it is written on is HAND_LIFT over
/// the rule, so that the letters stand clear of it.
pub const HAND_RULE: i32 = 84;
pub const HAND_LIFT: i32 = 8;
pub const HAND_H: i32 = HAND_RULE + 20;
pub const HAND_W: i32 = 612;
/// The side of the picture's inside at its largest.
pub const PICTURE_SIDE: i32 = 384;

/// The white the first letter of `t` keeps before it.
pub(crate) fn white_before(f: FontFace, px: f32, t: &str) -> i32 {
    let first: String = t.chars().take(1).collect();
    let (asc, w) = (font_ascent(f, px), font_measure(f, px, &first));
    let mut c = Canvas::default();
    if canvas_init(&mut c, w.max(1), asc + font_descent(f, px)) != 0 {
        return 0;
    }
    font_draw(&mut c, f, px, 0, asc, &first, 0);
    (0..c.w).find(|x| (0..c.h).any(|y| c.px[(y * c.stride + x) as usize] < 128)).unwrap_or(0)
}

/// How high a capital is.
pub(crate) fn capital(f: FontFace, px: f32) -> i32 {
    let (asc, w) = (font_ascent(f, px), font_measure(f, px, "H"));
    let mut c = Canvas::default();
    if canvas_init(&mut c, w.max(1), asc.max(1)) != 0 {
        return 0;
    }
    font_draw(&mut c, f, px, 0, asc, "H", 0);
    asc - (0..c.h).find(|y| (0..c.w).any(|x| c.px[(y * c.stride + x) as usize] < 128)).unwrap_or(asc)
}

impl Draw<'_> {
    /// The height of a line of `px` text.
    fn line_h(&self, px: f32) -> i32 {
        font_ascent(FontFace::Regular, px) + font_descent(FontFace::Regular, px)
    }

    /// How thick a line is, and a frame's. Where the page is shown smaller, a line of two pixels would come out as two or as
    /// one, by where it stands: one of a whole unit is as thick as the next.
    fn line(&self) -> i32 {
        ui_px(if self.v.shown_w == PAGE_W { 2.0 } else { 4.0 })
    }
    /// The gray of a quiet word: black where the page is shown smaller, and its small words are smaller still.
    fn quiet_gray(&self) -> u8 {
        if self.v.shown_w < PAGE_W { 0 } else { ui_gray(96) }
    }

    /// Keeps what stands `w` px wide from (x, y) as a word: nothing may lie on it.
    fn word(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.words.push(Rect::new(x, y, w, h));
    }

    /// A block's heading in the first row of r: its name in capitals, a little apart, over a line.
    fn heading(&mut self, r: Rect, name: &str) {
        let (f, name) = (FontFace::Caps, name.to_uppercase());
        // (a caption is this large at the least in a language with long words: it comes down before it is cut)
        let apart = 4;
        let wide = |px: f32| font_measure(f, px, &name) + apart * name.chars().count() as i32;
        let px = if wide(self.caption) <= r.w { self.caption } else { ui_small_size() };
        let base = r.y + HEAD_BASE;
        if wide(px) > r.w {
            font_draw_left(self.c, f, px, Rect::new(r.x, base - font_ascent(f, px), r.w, self.line_h(px)), &name, 0);
        } else {
            let mut x = r.x;
            for ch in name.chars() {
                x += font_draw(self.c, f, px, x, base, ch.encode_utf8(&mut [0; 4]), 0) + apart;
            }
        }
        ui_hline(self.c, r.x, r.x + r.w, r.y + RULE, self.line(), 0);
        // (the line too: a sticker that cut it would leave the heading in pieces)
        self.word(r.x, r.y, r.w, RULE + 4);
    }

    /// What a block with nothing in it says to its owner.
    fn quiet(&mut self, r: Rect, text: &str) {
        let room = Rect::new(r.x, r.y + ROW + UNDER / 2, r.w, 2 * self.line_h(self.caption));
        self.label(room, text, self.caption, 2, self.quiet_gray(), false);
    }

    /// Text at the top left of r, at `px` or, where it does not go on `lines` lines without a word being cut, a size down;
    /// a name's last line then ends in "...". Returns its height.
    fn label(&mut self, r: Rect, text: &str, px: f32, lines: i32, gray: u8, name: bool) -> i32 {
        let f = FontFace::Regular;
        let whole = |px: f32| if lines == 1 { font_measure(f, px, text) <= r.w } else { ui_wraps_whole(f, px, text, r.w) };
        let small = ui_small_size().min(px);
        let px = if whole(px) || !whole(small) && name { px } else { small };
        let mut widest = 0;
        let n = if lines == 1 { 1 } else { font_wrap_lines(f, px, text, r.w, Some(&mut widest)).clamp(1, lines) };
        let h = n * self.line_h(px);
        let at = Rect { h, ..r };
        match (name, n) {
            (true, 1) => font_draw_left_name(self.c, f, px, at, text, gray),
            (true, _) => _ = font_draw_wrapped_name(self.c, f, px, at, text, lines, gray),
            (false, _) => _ = font_draw_wrapped(self.c, f, px, at, text, lines, 0, false, gray),
        }
        let w = if n == 1 { font_measure(f, px, text).min(r.w) } else { widest.min(r.w) };
        self.word(r.x, r.y, w, h);
        h
    }

    /// A picture in the middle of r, which is its frame's inside: pixels at a whole number of the canvas's a cell, or of
    /// `unit` of them where there is room for one, a drawing at its size or smaller.
    fn art(&mut self, r: Rect, art: &Art, unit: i32) {
        match art {
            Art::Pixels(g) => cells(self.c, r, g, unit),
            Art::Ink(g) => {
                if let Some(p) = ink_picture(g, 1.0, r.w, r.h) {
                    lay_ink(self.c, &p, r.x + (r.w - p.w) / 2, r.y + (r.h - p.h) / 2);
                }
            }
        }
    }

    /// A picture's frame: a line, or a well in a theme with relief, the picture in the room `inside` it.
    fn framed(&mut self, r: Rect, inside: Rect, art: &Art, unit: i32) {
        self.art(inside, art, unit);
        ui_picture_frame(self.c, r, 0, 0, self.line());
        self.pictures.push(r);
    }

    // ---- the masthead ----

    /// Who it is: the picture, the name, the line by hand on its rule and the typed line under it.
    fn masthead(&mut self, r: Rect, stacked: bool) {
        let v = self.v;
        // the picture's side, and its inside's, which 16, 32 or 64 cells fill whole (in a theme that is drawn in units the
        // largest of them stands in the middle, in whole units)
        let (plain, inner) = if stacked { (400, PICTURE_SIDE) } else { (280, 256) };
        // (a well has two lines at its head and its left and three at its foot and its right: all of them are round the
        // picture and none is on it, with one more of white)
        let (side, air) = if spec().relief == Relief::Bevel { (inner + 7 * ui_unit(), 3 * ui_unit()) } else { (plain, (plain - inner) / 2) };
        let at = Rect::new(r.x, r.y, side, side);
        let plate = match &v.parts.picture {
            Some(p) => {
                self.framed(at, Rect::new(at.x + air, at.y + air, inner, inner), p, if spec().strokes == Strokes::Whole { ui_unit() } else { 1 });
                true
            }
            // (a place that waits, not a picture that is missing)
            None if !v.visitor => {
                ui_dash_rect(self.c, at, self.line(), 12, 9, 0);
                self.pictures.push(at);
                self.asks.push((MASTHEAD.to_string(), at));
                true
            }
            None => false,
        };
        // the words: under the picture, or beside it from its head to its foot
        let (x, w, mut y) = match (stacked, plate) {
            (true, true) => (r.x, r.w, r.y + plain + 20),
            (false, true) => (r.x + plain + 48, r.w - plain - 48, r.y - 4),
            (_, false) => (r.x, r.w, r.y - 4),
        };
        let has_name = !v.profile.name.is_empty();
        if has_name || !v.visitor {
            // TRANSLATORS: in the place of the name on one's own profile page while none is typed. 620 px, one line.
            let name = if has_name { v.profile.name.as_str() } else { c_("profile", "Your name") };
            let f = FontFace::Title;
            let (most, min) = (gui_page_title_px(), self.body);
            let px = match font_fit_px(f, most, min, name, w) {
                0.0 => min,
                px => px,
            };
            let (asc, desc) = (font_ascent(f, px), font_descent(f, px));
            let gray = if has_name { 0 } else { ui_gray(96) };
            // (its first letter on the edge everything else keeps, without the white a large letter has before it)
            font_draw_left_name(self.c, f, px, Rect::new(x - white_before(f, px, name), y + 84 - asc, w, asc + desc), name, gray);
            // (a display face's own height has air over its capitals: the letters are from here to here)
            self.word(x, y + 4, font_measure(f, px, name).min(w), 100);
            if !has_name {
                self.asks.push((MASTHEAD.to_string(), Rect::new(x, y, w, 104)));
            }
            y += 104;
        }
        // the line by hand: a tail goes under its rule, and ends before the typed line
        let hand = v.parts.line.as_ref();
        if hand.is_some() || !v.visitor {
            // (stacked it is on the heading's line of a block beside it; across, further from the name, down to the plate's foot)
            let rule = y + if stacked { 84 } else { 104 };
            if let Some(p) = hand.and_then(|g| ink_picture(g, 1.0, w - 8, HAND_H)) {
                let top = rule + HAND_H - HAND_RULE - p.h;
                lay_ink(self.c, &p, x + 4, top);
                self.word(x + 4, top, p.w, p.h);
            }
            ui_hline(self.c, x, x + w, rule, self.line(), 0);
            self.pictures.push(Rect::new(x, rule, w, 4));
            y = rule + 16;
        }
        if !v.profile.line.is_empty() {
            // (on one line as near to the page's text as it goes there, down to a caption, else on two where there are two)
            let (t, f) = (v.profile.line.as_str(), FontFace::Regular);
            let one = Some(font_fit_px(f, self.body, self.caption, t, w)).filter(|px| *px > 0.0).map(|px| (px, 1));
            let two = || [self.body, self.caption].into_iter().find(|px| ui_wraps_whole(f, *px, t, w)).map(|px| (px, 2));
            let (px, lines) = one.or_else(|| two().filter(|_| stacked)).unwrap_or((self.caption, if stacked { 2 } else { 1 }));
            self.label(Rect::new(x, y, w, 2 * ROW), &v.profile.line, px, lines, 0, true);
        }
    }

    // ---- the paper ----

    /// The paper: far lighter than what stands on it, and never under a word or a picture. It is the open field under the
    /// last block of each column, where there are PAPER_LEAST rows of it: a row or two of dots between two blocks, or at the
    /// foot, are no paper but a line nobody drew, and so is a column of them beside a block, where one stands behind a number
    /// as a full stop does. Its lines end where one meets another, so that none hangs in the air.
    fn paper(&mut self, page: &PageDrawn) {
        let id = self.v.profile.paper.as_str();
        if !PAPERS[1..].contains(&id) {
            return;
        }
        // the lines are on x = LEFT and y = TOP and every row from there
        const LEFT: i32 = 40;
        const TOP: i32 = ROW / 2;
        let holds = page.blocks.iter().map(|(_, b)| {
            let h = self.words.iter().chain(&self.pictures).filter(|r| rect_overlaps(**r, *b)).fold(RECT_EMPTY, |h, r| rect_union(h, *r));
            // (from the head of the sheet down to under the block, or to the foot where there is no field left)
            let foot = h.y + h.h + 24;
            let rows = (PAGE_H - TOP - foot).div_euclid(ROW) + 1;
            Rect::new(h.x - 44, 0, h.w + 88, if rows < PAPER_LEAST { PAGE_H } else { foot })
        });
        // (a theme without grays has the same paper in black, its lines in dots)
        let cut = spec().grays == Grays::Cut;
        if cut || id == "dots" {
            let holes: Vec<Rect> = holds.chain(page.stickers.iter().map(|s| s.1)).collect();
            let gray = if cut { 0 } else { 190 };
            let mut dot = |x: i32, y: i32| {
                let r = Rect::new(x, y, 4, 4);
                if holes.iter().all(|h| !rect_overlaps(*h, r)) {
                    canvas_fill(self.c, r, gray);
                }
            };
            let every = |dx: usize, dy: usize, dot: &mut dyn FnMut(i32, i32)| {
                (TOP..=PAGE_H - TOP).step_by(dy).for_each(|y| (LEFT..=PAGE_W - LEFT).step_by(dx).for_each(|x| dot(x, y)));
            };
            let row = ROW as usize;
            every(if id == "dots" { row } else { row / 2 }, row, &mut dot);
            if id == "graph" {
                every(row, row / 2, &mut dot);
            }
            return;
        }
        // (out to the lines round it; a sticker lies on the lines)
        let snapped = holds.map(|h| {
            let down = |v: i32, from: i32| from + (v - from).div_euclid(ROW) * ROW + 1;
            let (x, y) = (down(h.x, LEFT), down(h.y, TOP));
            let r = Rect::new(x, y, down(h.x + h.w + ROW - 1, LEFT) - 2 - x, down(h.y + h.h + ROW - 1, TOP) - 2 - y);
            // (without lines down the page there is none to end at: two blocks side by side leave nothing between them)
            if id == "graph" { r } else { Rect { x: r.x - 1, w: r.w + 2, ..r } }
        });
        let sheet = Rect::new(LEFT - 1, TOP - 1, PAGE_W - 2 * LEFT + 2, PAGE_H - 2 * TOP + 2);
        let clip = self.c.clip;
        for part in rect_subtract(sheet, &snapped.collect::<Vec<_>>()) {
            self.c.clip = rect_intersect(clip, part);
            (TOP..=PAGE_H - TOP).step_by(ROW as usize).for_each(|y| canvas_hline(self.c, 0, PAGE_W, y - 1, 2, 214));
            if id == "graph" {
                (LEFT..=PAGE_W - LEFT).step_by(ROW as usize).for_each(|x| canvas_vline(self.c, x - 1, 0, PAGE_H, 2, 214));
            }
        }
        self.c.clip = clip;
    }

    // ---- the stickers ----

    /// Where the stickers go, over the paper and the frames, each on the place it was put, and their pictures. A page moves its
    /// words when its layout, its theme or its numbers change, so a place is looked at each time: where something may not be
    /// covered, the sticker slides along that margin to the nearest free place, and where there is none it is not drawn.
    fn stickers(&self, out: &mut PageDrawn) -> Vec<Rc<Canvas>> {
        let mut inks = Vec::new();
        for s in &self.v.profile.stickers {
            let Some(Some(g)) = self.v.parts.stickers.get(s.n - 1) else {
                // (a newer version's is on its page: nobody else's to give away)
                if !self.v.parts.unread.contains(&(Part::Sticker(s.n - 1), StickerErr::NewerPen)) {
                    out.lost.push(s.n);
                }
                continue;
            };
            let base = if s.at == SHEET { Some(Rect::new(0, 0, PAGE_W, PAGE_H)) } else { out.blocks.iter().find(|(w, _)| *w == s.at).map(|(_, r)| *r) };
            let Some((base, p)) = base.and_then(|b| Some((b, ink_picture(g, s.scale as f32 / 100.0, STICKER_SIDE, STICKER_SIDE)?))) else {
                out.lost.push(s.n);
                continue;
            };
            let (x, y) = corner_at(base, s.corner);
            let (x, y) = (x + s.dx * ROW / 100, y + s.dy * ROW / 100);
            // (with the white round it)
            let size = (p.w + 2 * STICKER_EDGE, p.h + 2 * STICKER_EDGE);
            match sticker_lies(&self.words, &out.stickers, size, x, y) {
                Some(r) => {
                    inks.push(p);
                    out.stickers.push((s.n, r));
                }
                None => out.lost.push(s.n),
            }
        }
        inks
    }
}

/// The fewest rows that are a field of paper.
const PAPER_LEAST: i32 = 3;

/// A sticker's longest side on the page, the white round it, and how far it may slide from where it was put.
pub const STICKER_SIDE: i32 = 336;
const STICKER_EDGE: i32 = 10;
const STICKER_SLIDE: i32 = 6 * ROW;

/// Where a corner of r is.
pub fn corner_at(r: Rect, c: Corner) -> (i32, i32) {
    let right = matches!(c, Corner::TopRight | Corner::BottomRight);
    let foot = matches!(c, Corner::BottomLeft | Corner::BottomRight);
    (r.x + if right { r.w } else { 0 }, r.y + if foot { r.h } else { 0 })
}
/// How much of the page a sticker takes at `scale` percent of its ink's size, the white round it with it.
pub fn sticker_size(g: &Group, scale: i32) -> (i32, i32) {
    let (w, h) = ink_size(g, ink_scale(g, scale as f32 / 100.0, STICKER_SIDE, STICKER_SIDE));
    (w + 2 * STICKER_EDGE, h + 2 * STICKER_EDGE)
}
/// Where one of this size lies with its middle at (x, y), wholly on the sheet: one put a little over its edge begins at it.
pub fn sticker_rect((w, h): (i32, i32), x: i32, y: i32) -> Rect {
    let (x, y) = (x.min(PAGE_W - (w + 1) / 2).max(w / 2), y.min(PAGE_H - (h + 1) / 2).max(h / 2));
    Rect::new(x - w / 2, y - h / 2, w, h)
}
/// Where it comes to lie: there, or as near as it can slide to where it is on no word and on no other sticker.
pub fn sticker_lies(words: &[Rect], others: &[(usize, Rect)], size: (i32, i32), x: i32, y: i32) -> Option<Rect> {
    let sheet = Rect::new(0, 0, PAGE_W, PAGE_H);
    let at = sticker_rect(size, x, y);
    let free = |(dx, dy): (i32, i32)| {
        let r = Rect { x: at.x + dx, y: at.y + dy, ..at };
        let clear = |o: &Rect| !rect_overlaps(*o, r);
        (rect_contains_rect(sheet, r) && words.iter().all(clear) && others.iter().all(|(_, o)| clear(o))).then_some(r)
    };
    (0..=STICKER_SLIDE).step_by(8).find_map(|d| [(d, 0), (-d, 0), (0, d), (0, -d)].into_iter().find_map(free))
}

/// Lays a sticker in r: its ink on a piece of white cut round it, STICKER_EDGE px wide, and whole inside its outline, as a
/// paper sticker is, so that what is under it does not show through.
fn lay_sticker(c: &mut Canvas, ink: &Canvas, r: Rect) {
    let (w, h) = (r.w as usize, r.h as usize);
    let mut cut = vec![false; w * h];
    // (what a disc of the edge's width touches as its middle goes over the ink)
    let e = STICKER_EDGE;
    for y in 0..ink.h {
        for x in (0..ink.w).filter(|x| ink.px[(y * ink.stride + x) as usize] < 200) {
            for dy in -e..=e {
                let half = ((e * e - dy * dy) as f32).sqrt() as i32;
                let at = (y + e + dy) as usize * w + (x + e - half) as usize;
                cut[at..=at + 2 * half as usize].fill(true);
            }
        }
    }
    // the ground is what can be reached from the edge: the rest is the sticker
    let mut ground = vec![false; w * h];
    let mut next: Vec<usize> = (0..w).chain((h - 1) * w..h * w).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
    while let Some(i) = next.pop() {
        if ground[i] || cut[i] {
            continue;
        }
        ground[i] = true;
        let (x, y) = (i % w, i / w);
        next.extend([(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten());
    }
    for (i, _) in ground.iter().enumerate().filter(|(_, g)| !**g) {
        canvas_fill(c, Rect::new(r.x + (i % w) as i32, r.y + (i / w) as i32, 1, 1), 255);
    }
    lay_ink(c, ink, r.x + e, r.y + e);
}

// ---- the ledger ----

/// A line of the ledger: its label, and its value, in pieces that may go on a second line.
pub(crate) struct Fact {
    pub label: &'static str,
    pub value: Vec<String>,
    /// false: words in the place of a number that is still to come
    pub known: bool,
}

/// The ledger's lines, by their ids in profile.ini, in their order.
pub const LEDGER_LINES: [&str; 6] = ["tool", "strokes", "pages", "notebooks", "mostly", "since"];

/// What a line of the ledger is called.
pub fn ledger_label(id: &str) -> &'static str {
    match id {
        // TRANSLATORS: the lines of the profile page's Ledger, a label at the left, its value at the right and dots between: this
        // one's value is a pen's name ("Mechanical pencil"), and both together have 620 px at 34 to 44 px, so a short label.
        "tool" => c_("ledger", "Favorite tool"),
        // TRANSLATORS: a line of the profile page's Ledger: how many strokes of a pen, all pages together ("128,400").
        "strokes" => c_("ledger", "Strokes"),
        // TRANSLATORS: a line of the profile page's Ledger: how many pages have ink on them ("1,212").
        "pages" => c_("ledger", "Pages"),
        "notebooks" => c_("ledger", "Notebooks"),
        // TRANSLATORS: a line of the profile page's Ledger, what the pages are mostly for: "Mostly ... writing 61, drawing 22".
        "mostly" => c_("ledger", "Mostly"),
        // TRANSLATORS: a line of the profile page's Ledger, the month the oldest notebook was made: "Since ... March 2025".
        "since" => c_("ledger", "Since"),
        _ => "",
    }
}

/// What a line of the ledger says, as it is counted: its words are made where it is read, in the reader's language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FactValue {
    Count(u64),
    /// a pen, by ToolKind's number
    Tool(i32),
    /// what the pages are mostly for, the most first, each with its share in percent
    Mostly(Vec<(InkKind, u32)>),
    Since(Month),
}
/// How many of the kinds the ledger names.
pub(crate) const MOSTLY_MAX: usize = 3;

/// What is known of the ledger's lines, by their ids and in their order; what the owner hid is left out.
pub fn fact_values(v: &View) -> Vec<(&'static str, FactValue)> {
    let p = v.profile;
    let n = p.numbers.as_ref();
    let value = |id: &str| match id {
        "tool" => n?.pen.filter(|t| (0..TOOL_COUNT as i32).contains(t)).map(FactValue::Tool),
        "strokes" => Some(FactValue::Count(n?.strokes)),
        "pages" => Some(FactValue::Count(n?.pages)),
        "notebooks" => n.map(|n| n.notebooks).or(v.books).map(FactValue::Count),
        "mostly" => {
            let t = InkTotals { pages: n?.kinds, ..InkTotals::default() };
            Some(t.mostly().into_iter().take(MOSTLY_MAX).collect::<Vec<_>>()).filter(|m| !m.is_empty()).map(FactValue::Mostly)
        }
        "since" => p.since.map(FactValue::Since),
        _ => None,
    };
    LEDGER_LINES.into_iter().filter(|id| !p.hide.iter().any(|h| h == id)).filter_map(|id| Some((id, value(id)?))).collect()
}
/// It in words, in pieces that may go on a second line.
pub(crate) fn fact_words(value: &FactValue) -> Vec<String> {
    match value {
        FactValue::Count(n) => vec![count_text(*n)],
        FactValue::Tool(t) => vec![tool_label(ToolKind(*t)).to_string()],
        FactValue::Mostly(m) => m.iter().map(|(k, share)| cformat!(kind_words(*k), *share)).collect(),
        FactValue::Since(m) => vec![month_text(*m, false)],
    }
}

/// The lines there are to show, in their order: what is known (`fact_values`), and while the pages are counted for the first
/// time the ones that wait for it.
fn facts(v: &View) -> Vec<Fact> {
    let known = fact_values(v);
    let wait = v.counting && v.profile.numbers.is_none();
    let line = |id: &'static str| {
        if let Some((_, value)) = known.iter().find(|k| k.0 == id) {
            return Some(Fact { label: ledger_label(id), value: fact_words(value), known: true });
        }
        let waits = wait && !matches!(id, "notebooks" | "since") && !v.profile.hide.iter().any(|h| h == id);
        // TRANSLATORS: in the place of a number on the profile page while the pages are being counted for the first time.
        waits.then(|| Fact { label: ledger_label(id), value: vec![c_("profile", "Counting...").to_string()], known: false })
    };
    LEDGER_LINES.into_iter().filter_map(line).collect()
}

/// The ledger as it reads, a | between its lines: for the probes.
pub fn profile_ledger_text(v: &View) -> String {
    facts(v).into_iter().map(|f| format!("{}: {}", f.label, f.value.join(", "))).collect::<Vec<_>>().join(" | ")
}

/// What the ink of a page is for, with its share of the pages.
fn kind_words(k: InkKind) -> &'static str {
    match k {
        // TRANSLATORS: what the pages are mostly for, on the profile page: %d is a share in percent, without its sign, and
        // several stand on a line with commas between: "writing 61, drawing 22, pixel art 9". Lowercase.
        InkKind::Notes => c_("ledger", "writing %d"),
        InkKind::Drawing => c_("ledger", "drawing %d"),
        // TRANSLATORS: as "writing %d": pages of documents (a PDF, a book) that were written on.
        InkKind::MarkedUp => c_("ledger", "marked up %d"),
        InkKind::PixelArt => c_("ledger", "pixel art %d"),
        // TRANSLATORS: as "writing %d": notes typed on a keyboard, counted as pages.
        InkKind::Typed => c_("ledger", "typing %d"),
    }
}

/// How the ledger's n lines stand at a width: one under another, or in two columns where the page's whole width is theirs.
/// Each column's lines, and its left edge and width in the block.
fn ledger_columns(n: usize, w: i32) -> Vec<(std::ops::Range<usize>, i32, i32)> {
    if w < 1200 {
        return vec![(0..n, 0, w)];
    }
    let (half, cw) = (n.div_ceil(2), (w - 80) / 2 / 4 * 4);
    vec![(0..half, 0, cw), (half..n, w - cw, cw)]
}

/// The ledger set in type for columns `w` wide: its size, and each line's value in one line or two.
struct Set {
    px: f32,
    values: Vec<Vec<String>>,
}

/// The value of `f` at `px` beside its label, with a leader of three dots and their air between them, and what does not go
/// there on a line under it: whole shares of the pages, or the words of a name (`two`). None where that does not hold it;
/// the smallest shares may go.
pub(crate) fn ledger_line(f: &Fact, px: f32, w: i32, two: bool) -> Option<Vec<String>> {
    let width = |t: &str| font_measure(FontFace::Regular, px, t);
    let room = w - width(f.label) - LEAD;
    let shares = f.value.len() > 1;
    let (parts, with, end) = if shares { (f.value.iter().map(String::as_str).collect::<Vec<_>>(), ", ", ",") } else { (f.value[0].split(' ').collect(), " ", "") };
    let all = parts.join(with);
    if width(&all) <= room {
        return Some(vec![all]);
    }
    if !shares && !two {
        return None;
    }
    let n = (1..parts.len()).rev().find(|n| width(&(parts[..*n].join(with) + end)) <= room)?;
    let m = (n + 1..=parts.len()).rev().find(|m| width(&parts[n..*m].join(with)) <= w).filter(|m| shares || *m == parts.len())?;
    Some(vec![parts[..n].join(with) + end, parts[n..m].join(with)])
}

/// All of it at one size: the page's text, or the captions', whichever has a pen's name whole beside its label; then with the
/// name on two lines, and last the smallest there is.
fn ledger_set(f: &[Fact], w: i32, body: f32, caption: f32) -> Set {
    let small = ui_small_size();
    let set = |px: f32, two: bool| f.iter().map(|f| ledger_line(f, px, w, two)).collect::<Option<Vec<_>>>().map(|values| Set { px, values });
    let any = || Set { px: small, values: f.iter().map(|f| ledger_line(f, small, w, true).unwrap_or_else(|| vec![f.value[0].clone()])).collect() };
    set(body, false).or_else(|| set(caption, false)).or_else(|| set(body, true)).unwrap_or_else(any)
}

/// The rows it is given: a line each, one more for the shares, and one for a name with too many letters to stand beside its
/// label. By their number, not their width: the page is arranged alike in every look, with its stickers where they were put.
fn ledger_rows(v: &View, w: i32) -> i32 {
    let f = facts(v);
    let lines = |f: &Fact, w: i32| 1 + (f.value.len() > 1 || (f.label.chars().count() + f.value[0].chars().count()) as i32 * LETTER + LEAD > w) as i32;
    let most = ledger_columns(f.len(), w).into_iter().map(|c| f[c.0].iter().map(|f| lines(f, c.2)).sum::<i32>()).max().unwrap_or(0);
    if most == 0 { 0 } else { 1 + most }
}
/// A letter's width as the ledger's rows are counted, the widest face's at the page's size.
const LETTER: i32 = 20;
/// What a line keeps between its label and its value: a leader of three dots and the air at its ends.
const LEAD: i32 = 2 * AIR + 40;

fn ledger_draw(d: &mut Draw, r: Rect) {
    let f = facts(d.v);
    let columns = ledger_columns(f.len(), r.w);
    let set = ledger_set(&f, columns[0].2, d.body, d.caption);
    for (lines, x, w) in columns {
        // (with fewer rows than it takes, the smallest shares go first)
        let mut spare = r.h / ROW - 1 - lines.len() as i32;
        let mut y = r.y + ROW;
        for (f, value) in f[lines.clone()].iter().zip(&set.values[lines]).take((r.h / ROW - 1).max(0) as usize) {
            let two = value.len() > 1 && spare > 0;
            d.fact(Rect::new(r.x + x, y, w, ROW), f, if two { value } else { &value[..1] }, set.px);
            spare -= two as i32;
            y += (1 + two as i32) * ROW;
        }
    }
}

impl Draw<'_> {
    /// A line of the ledger in r, a row high: the label, the leader, the value at the right, and what is left of the value on
    /// the row under it.
    fn fact(&mut self, r: Rect, f: &Fact, value: &[String], px: f32) {
        let face = FontFace::Regular;
        let (asc, desc) = (font_ascent(face, px), font_descent(face, px));
        let base = |row: i32| r.y + row * ROW + (ROW - asc - desc) / 2 + asc;
        let label = font_measure(face, px, f.label);
        font_draw(self.c, face, px, r.x, base(0), f.label, 0);
        let gray = if f.known { 0 } else { self.quiet_gray() };
        for (k, text) in value.iter().enumerate() {
            // (with the smallest shares gone the last one has no comma after it)
            let (text, k) = (if k + 1 == value.len() { text.trim_end_matches(',') } else { text }, k as i32);
            let w = font_measure(face, px, text).min(if k == 0 { r.w - label - AIR } else { r.w });
            let x = r.x + r.w - w;
            // (drawn as a label is: what is cut is heard of)
            font_draw_left(self.c, face, px, Rect::new(x, base(k) - asc, w, asc + desc), text, gray);
            // (the whole line is its words: a sticker on its dots would part the label from its number)
            if k == 0 {
                ui_leader(self.c, r.x + label + AIR, x - AIR, base(0));
                self.word(r.x, r.y, r.w, ROW);
            } else {
                self.word(x, r.y + k * ROW, w, ROW);
            }
        }
    }
}

// ---- the stamps ----

const SEAL_SIDE: i32 = 100;
/// From one line of seals to the next: the seal, its name, its month and air.
const SEAL_PITCH: i32 = 4 * ROW;
/// The narrowest a mark is, its name under it, and what is between two.
const SEAL_CELL: i32 = 288;
const SEAL_BETWEEN: i32 = 20;

/// The marks that were earned and are known here, in the order they came.
pub(crate) fn marks(v: &View) -> Vec<(&'static Mark, Option<Month>)> {
    v.profile.stamps.iter().filter_map(|s| Some((MARKS.iter().find(|m| m.id == s.id)?, s.month))).collect()
}

fn stamps_rows(v: &View, w: i32) -> i32 {
    match marks(v).len() as i32 {
        0 => 0,
        // (under the seals of the last line there is no more air to keep)
        n => 1 + (n + across(w, SEAL_CELL, SEAL_BETWEEN).0 - 1) / across(w, SEAL_CELL, SEAL_BETWEEN).0 * SEAL_PITCH / ROW,
    }
}

/// The seals, each with its name and its month under it: as many lines of them as the rows hold, and of more marks than
/// that the last ones earned.
fn stamps_draw(d: &mut Draw, r: Rect) {
    let (n, cell) = across(r.w, SEAL_CELL, SEAL_BETWEEN);
    let room = ((r.h - ROW) / SEAL_PITCH * n).max(0) as usize;
    let all = marks(d.v);
    for (k, (mark, month)) in all[all.len().saturating_sub(room)..].iter().enumerate() {
        let k = k as i32;
        let (x, y) = (r.x + k % n * (cell + SEAL_BETWEEN), r.y + ROW + UNDER + k / n * SEAL_PITCH);
        ui_seal(d.c, Rect::new(x, y, SEAL_SIDE, SEAL_SIDE), &mark.seal);
        d.word(x, y, SEAL_SIDE, SEAL_SIDE);
        let under = Rect::new(x, y + SEAL_SIDE + 12, cell, ROW);
        d.under_seal(under, c_("mark", mark.name), 0);
        if let Some(m) = month {
            d.under_seal(Rect { y: under.y + d.line_h(d.caption), ..under }, &month_text(*m, true), d.quiet_gray());
        }
    }
}

impl Draw<'_> {
    /// A mark's name, or its month: one line at the captions' size, all of them alike. A name too long for that is cut, and
    /// the fit check (docs/SIM.md) hears of it: a shorter one is wanted, not a smaller one.
    fn under_seal(&mut self, r: Rect, text: &str, gray: u8) {
        let f = FontFace::Regular;
        let h = self.line_h(self.caption);
        font_draw_left(self.c, f, self.caption, Rect { h, ..r }, text, gray);
        self.word(r.x, r.y, font_measure(f, self.caption, text).min(r.w), h);
    }
}

// ---- the works ----

/// The works that are there, by their places.
fn works(v: &View) -> Vec<usize> {
    (0..PROFILE_WORKS).filter(|i| v.parts.works[*i].is_some()).collect()
}
/// The widest a work's frame gets: 4 by 3 in the rows a block has at most.
const WORK_W: i32 = 368;
/// Under a frame: the air and two lines of its title.
const TITLE_H: i32 = 12 + 88;

fn work_w(n: i32, w: i32) -> i32 {
    ((w - (n - 1) * BETWEEN) / n).min(WORK_W) / 4 * 4
}
fn featured_rows(v: &View, w: i32) -> i32 {
    match works(v).len() as i32 {
        0 => 0,
        n => rows_of(work_w(n, w) * 3 / 4 + TITLE_H).max(6),
    }
}

/// The works side by side in frames of one size, a title under each.
fn featured_draw(d: &mut Draw, r: Rect) {
    let works = works(d.v);
    let w = work_w(works.len() as i32, r.w).min((r.h - ROW - UNDER - TITLE_H) * 4 / 3) / 4 * 4;
    let h = w * 3 / 4 / 4 * 4;
    let v = d.v;
    for (k, (i, art)) in works.into_iter().filter_map(|i| Some((i, v.parts.works[i].as_ref()?))).enumerate() {
        let f = Rect::new(r.x + k as i32 * (w + BETWEEN), r.y + ROW + UNDER, w, h);
        d.framed(f, rect_inflate(f, -16), art, 1);
        if !v.profile.works[i].is_empty() {
            d.label(Rect::new(f.x, f.y + h + 12, w + 16, 88), &v.profile.works[i], d.caption, 2, 0, true);
        }
    }
}

// ---- the shelf ----

const COVER_W: i32 = 168;
/// From one cover to the next at the most.
const COVER_PITCH: i32 = 272;
/// Books of four makes stand on it, by their places: how high each is, in hundredths of its width, and whether a band goes
/// round it in place of a label. (No book is told by its make: a cover says nothing of what is in it.)
const MAKES: [(i32, bool); PROFILE_COVERS] = [(108, false), (133, true), (120, false), (114, false)];

fn shelf_rows(v: &View, _w: i32) -> i32 {
    if v.covers.iter().all(String::is_empty) {
        0
    } else {
        7
    }
}

/// The notebooks chosen, each a plain cover with its title under it, standing on one line: spread from one end of it to the
/// other, but no further apart than in a column.
fn shelf_draw(d: &mut Draw, r: Rect) {
    let n = PROFILE_COVERS as i32;
    let w = ((r.w - (n - 1) * 32) / n - 8).min(COVER_W) / 4 * 4;
    let at = |k: i32| (k * (r.w - w) / (n - 1)).min(k * COVER_PITCH) / 4 * 4;
    let foot = r.y + ROW + UNDER + w * 133 / 100 / 4 * 4;
    let v = d.v;
    for (k, title) in v.covers.iter().filter(|t| !t.is_empty()).enumerate() {
        let (high, band) = MAKES[k];
        let (k, h) = (k as i32, w * high / 100 / 4 * 4);
        let b = Rect::new(r.x + at(k), foot - h, w, h);
        d.cover(b, band);
        // (a title keeps as far from the next as two things side by side do, or two of them read as one; a long word may
        // come nearer, and the last title a little out into the margin)
        let room = if k + 1 < n { at(k + 1) - at(k) } else { w + BETWEEN + 20 };
        let whole = ui_wraps_whole(FontFace::Regular, d.caption, title, room - BETWEEN);
        d.label(Rect::new(b.x, foot + 12, room - if whole { BETWEEN } else { 12 }, 88), title, d.caption, 2, 0, true);
    }
}

impl Draw<'_> {
    /// A plain cover: its edge, its spine, and a label or a band.
    fn cover(&mut self, r: Rect, band: bool) {
        let t = self.line();
        ui_frame(self.c, r, ui_px(10.0), 0, false, t);
        ui_vline(self.c, r.x + r.w / 7 / 4 * 4, r.y, r.y + r.h, t, 0);
        if band {
            ui_vline(self.c, r.x + r.w * 5 / 6 / 4 * 4, r.y, r.y + r.h, ui_px(6.0), 0);
        } else {
            ui_frame(self.c, Rect::new(r.x + r.w / 3 / 4 * 4, r.y + 28, r.w / 2 / 4 * 4, 28), 0, 0, false, t);
        }
        self.pictures.push(r);
    }
}

// ---- the note ----

/// The rows a note takes on the page, its heading's among them.
pub const NOTE_ROWS: std::ops::RangeInclusive<i32> = 4..=8;
/// The room its ink has in a block of so many rows.
pub fn note_room(rows: i32) -> i32 {
    (rows - 1) * ROW - UNDER
}

fn note_rows(v: &View, w: i32) -> i32 {
    v.parts.note.as_ref().map_or(0, |g| rows_of(ink_height(g, w)).max(*NOTE_ROWS.start()))
}

/// The handwriting, as it was written, or smaller where the block is.
fn note_draw(d: &mut Draw, r: Rect) {
    let v = d.v;
    let room = Rect::new(r.x, r.y + ROW + UNDER, r.w, r.h - ROW - UNDER);
    if let Some(p) = v.parts.note.as_ref().and_then(|g| ink_picture(g, 1.0, room.w, room.h)) {
        lay_ink(d.c, &p, room.x, room.y);
        d.word(room.x, room.y, p.w, p.h);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A stroke of ink from corner to corner of w by h, as a picture.
    fn ink(w: i32, h: i32) -> Group {
        let mut params = ToolParams::default();
        tool_params_default(TOOL_BALLPOINT, &mut params);
        let mut s = stroke_new(TOOL_BALLPOINT, &params, 7);
        for (i, (x, y)) in [(6, 6), (w / 2, h - 6), (w - 6, 6)].into_iter().enumerate() {
            stroke_append(&mut s, &PenSample { x: x as f32, y: y as f32, pressure: 0.7, t_ms: i as u32 * 20, ..PenSample::default() }, 300.0);
        }
        Group { w, h, strokes: vec![s], box_: Rect::new(0, 0, w, h), ..Group::default() }
    }
    fn all_blocks(words: &str) -> Option<Vec<BlockLine>> {
        Some(words.split(' ').filter(|w| !w.is_empty()).map(|w| BlockLine { word: w.into(), choices: String::new() }).collect())
    }
    /// A page with everything on it.
    pub(crate) fn full() -> (Profile, ProfileParts) {
        let p = Profile {
            name: "Wren Halloway".into(),
            line: "Notes, maps and small machines.".into(),
            paper: "dots".into(),
            blocks: all_blocks("ledger stamps featured shelf note"),
            stamps: MARKS.iter().enumerate().map(|(i, m)| Earned::new(m.id, Some(Month { y: 2026, m: i as u8 + 1 }))).collect(),
            since: Some(Month { y: 2025, m: 9 }),
            numbers: Some(Numbers { strokes: 1_128_400, pages: 11_212, notebooks: 137, pen: Some(TOOL_FINELINER.0), kinds: [739, 0, 267, 109, 97] }),
            works: ["Moth study".into(), "Harbour".into(), "The garden, mapped".into()],
            covers: ["Field notes".into(), "Sketchbook".into(), "Journal 2026".into(), "Maps".into()],
            stickers: vec![StickerPlace::new(1, SHEET, Corner::BottomRight, -200, -200, 100)],
            ..Profile::default()
        };
        let parts = ProfileParts {
            picture: Some(Art::Pixels(PixGrid { w: 32, h: 32, cells: (0..32 * 32).map(|i| (i % 17) as u8).collect() })),
            line: Some(ink(470, 84)),
            note: Some(ink(600, 300)),
            works: [Some(Art::Ink(ink(900, 900))), Some(Art::Pixels(PixGrid { w: 16, h: 16, cells: vec![9; 256] })), Some(Art::Ink(ink(1300, 400)))],
            stickers: std::array::from_fn(|i| (i < 2).then(|| ink(110, 110))),
            ..ProfileParts::default()
        };
        (p, parts)
    }
    fn draw(p: &Profile, parts: &ProfileParts, visitor: bool) -> (Canvas, PageDrawn) {
        draw_for(p, parts, visitor, PAGE_W)
    }
    fn draw_for(p: &Profile, parts: &ProfileParts, visitor: bool, shown_w: i32) -> (Canvas, PageDrawn) {
        assert_eq!(font_init(), 0);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, PAGE_W, PAGE_H), 0);
        let d = profile_draw(&mut c, &View { profile: p, parts, covers: &p.covers, counting: false, books: None, visitor, shown_w });
        (c, d)
    }
    fn block(d: &PageDrawn, word: &str) -> Rect {
        d.blocks.iter().find(|b| b.0 == word).unwrap_or_else(|| panic!("no {word}")).1
    }
    /// The words that begin in r, the heading's line left out.
    fn words_in(d: &PageDrawn, r: Rect) -> Vec<Rect> {
        d.words.iter().filter(|w| rect_contains(r, w.x, w.y) && w.h != RULE + 4).copied().collect()
    }
    fn words_of(d: &PageDrawn) -> Vec<&str> {
        d.blocks.iter().map(|b| b.0.as_str()).collect()
    }
    fn dark(c: &Canvas, r: Rect) -> bool {
        (r.y..r.y + r.h).any(|y| (r.x..r.x + r.w).any(|x| c.px[(y * c.stride + x) as usize] < 128))
    }

    // One page, whoever looks: the same blocks at the same places in every theme, the same pixels in a viewer's of any other,
    // and no word outside its block or over another.
    #[test]
    fn a_page_is_one_page_in_every_look() {
        let (mut p, parts) = full();
        for l in &LAYOUTS {
            p.layout = l.id.into();
            let mut first: Option<PageDrawn> = None;
            for theme in UiTheme::ALL {
                p.theme = theme.spec().id.into();
                let (c, d) = draw(&p, &parts, false);
                for other in UiTheme::ALL {
                    ui_in_theme(other, || assert_eq!(draw(&p, &parts, false).0.px, c.px, "{}: {theme:?} in {other:?}", l.id));
                }
                for (i, w) in d.words.iter().enumerate() {
                    // (the title of a work or a cover may reach a little into the air beside it)
                    assert!(d.blocks.iter().any(|(_, b)| rect_contains_rect(Rect { w: b.w + 20, ..*b }, *w)), "{} {theme:?}: {w:?} is in no block", l.id);
                    assert!(d.words[i + 1..].iter().all(|o| rect_intersect(*w, *o).h <= 4), "{} {theme:?}: {w:?} is under another", l.id);
                }
                let first = first.get_or_insert_with(|| d.clone());
                assert_eq!((&first.blocks, &first.left_off), (&d.blocks, &d.left_off), "{} {theme:?}", l.id);
            }
        }
    }

    // The paper is a field: under the last block of its column and nowhere else, three rows of it or none.
    #[test]
    fn paper_is_the_open_field_under_the_blocks() {
        let (mut p, parts) = full();
        p.stickers.clear();
        for l in &LAYOUTS {
            p.layout = l.id.into();
            for paper in &PAPERS[1..] {
                p.paper = (*paper).into();
                for theme in UiTheme::ALL {
                    p.theme = theme.spec().id.into();
                    let bare = draw(&Profile { paper: "blank".into(), ..p.clone() }, &parts, false).0;
                    let (c, d) = draw(&p, &parts, false);
                    let mut rows = std::collections::BTreeSet::new();
                    for i in (0..c.px.len()).filter(|i| c.px[*i] != bare.px[*i]) {
                        let (x, y) = (i as i32 % c.stride, i as i32 / c.stride);
                        rows.insert(y / ROW);
                        let under = |b: &Rect| (b.x - 44..b.x + b.w + 44).contains(&x) && b.y > y;
                        assert!(!d.blocks.iter().any(|b| under(&b.1)), "{} {paper} {theme:?}: paper at {x} {y}, over a block", l.id);
                    }
                    assert!(rows.is_empty() || rows.len() as i32 >= PAPER_LEAST, "{} {paper} {theme:?}: {rows:?}", l.id);
                    // (this page leaves a field in two of the layouts)
                    assert!(l.id == "column" || rows.len() > 3, "{} {paper} {theme:?}: {rows:?}", l.id);
                }
            }
        }
    }

    // What stands side by side reads apart, and what has an edge to stand on is on it: the shelf from one end of its line to
    // the other, the name, a seal and its name.
    #[test]
    fn the_page_keeps_its_edges() {
        let (mut p, parts) = full();
        p.covers[2] = "Journals 2026".into(); // (which goes beside the next title in one theme, and would touch it nearly)
        for theme in UiTheme::ALL {
            p.theme = theme.spec().id.into();
            for l in &LAYOUTS {
                p.layout = l.id.into();
                let (c, d) = draw(&p, &parts, false);
                let shelf = block(&d, "shelf");
                let titles = words_in(&d, shelf);
                assert_eq!(titles.len(), PROFILE_COVERS);
                for t in titles.windows(2) {
                    let gap = t[1].x - t[0].x - t[0].w;
                    assert!(gap >= if l.id == "two" { BETWEEN } else { 12 }, "{} {theme:?}: {gap} px between two titles", l.id);
                }
                if l.id != "column" {
                    let last = Rect::new(shelf.x + shelf.w - 4, titles[3].y - 60, 4, 1);
                    assert!(dark(&c, last), "{} {theme:?}: no cover at the end of the line", l.id);
                }
                let stamps = words_in(&d, block(&d, "stamps"));
                let seal = stamps.iter().find(|w| (w.w, w.h) == (SEAL_SIDE, SEAL_SIDE)).unwrap();
                let name = stamps.iter().find(|w| w.x == seal.x && w.y > seal.y).unwrap();
                assert_eq!(name.y - seal.y - seal.h, 12);
                // (the name's first letter: the first ink of its rows, right of the plate where that is beside it)
                let head = block(&d, MASTHEAD);
                let (x, y) = if l.id == "two" { (head.x, head.y + 400 + 24) } else { (head.x + 280 + 48, head.y) };
                assert!(dark(&c, Rect::new(x, y, 2, 100)) && !dark(&c, Rect::new(x - 40, y, 38, 100)), "{} {theme:?}: the name is off its edge", l.id);
            }
        }
    }

    // On a first page the rule to write on goes on in the heading's line of the block beside it.
    #[test]
    fn the_rule_by_hand_meets_the_line_beside_it() {
        let p = Profile {
            numbers: Some(Numbers { notebooks: 1, ..Numbers::default() }),
            stamps: MARKS[..6].iter().map(|m| Earned::new(m.id, None)).collect(),
            ..Profile::default()
        };
        let (c, d) = draw(&p, &ProfileParts::default(), false);
        let (head, shelf) = (block(&d, MASTHEAD), block(&d, "shelf"));
        let line = |r: Rect, y: i32| (r.x..r.x + r.w).all(|x| c.px[(y * c.stride + x) as usize] < 128);
        let y = shelf.y + RULE;
        assert!(line(shelf, y) && line(head, y) && !line(head, y - 1) && !line(shelf, y - 1), "{:?} {:?}", head, shelf);
        // (and the place for a picture is dashes, not a frame with nothing in it)
        assert!(dark(&c, Rect::new(head.x, head.y, 400, 1)) && !line(Rect::new(head.x, head.y, 400, 1), head.y));
    }

    // A picture of cells is whole, each cell as wide as the next: in whole units where the theme is drawn in them, and with
    // none of it under its frame.
    #[test]
    fn a_picture_keeps_all_its_cells() {
        let (mut p, mut parts) = full();
        (p.paper, p.works, parts.works) = (String::new(), Default::default(), Default::default());
        for theme in UiTheme::ALL {
            p.theme = theme.spec().id.into();
            for (layout, most) in [("two", 384), ("board", 256)] {
                p.layout = layout.into();
                for n in [16, 32, 64] {
                    parts.picture = Some(Art::Pixels(PixGrid { w: n, h: n, cells: vec![6; (n * n) as usize] }));
                    let (c, d) = draw(&p, &parts, false);
                    let plate = Rect::new(d.blocks[0].1.x, d.blocks[0].1.y, most + 28, most + 28);
                    let cells = (0..c.px.len()).filter(|i| c.px[*i] == 255 - 17 * 6 && rect_contains(plate, *i as i32 % c.stride, *i as i32 / c.stride)).count() as i32;
                    // (64 cells of 6 px would be a unit and a half each)
                    let side = if n == 64 && theme.spec().strokes == Strokes::Whole { 256 } else { most };
                    assert_eq!(cells, side * side, "{theme:?} {layout} {n}");
                }
            }
        }
    }

    // Shown smaller, on a screen of 1404 by 1872 (1304) or sideways (1320), each line of the page is as thick as the next.
    #[test]
    fn lines_are_alike_when_the_page_is_shown_small() {
        let (mut p, parts) = full();
        for theme in UiTheme::ALL {
            p.theme = theme.spec().id.into();
            for w in [983, 1304, 1320, 1433] {
                let (c, d) = draw_for(&p, &parts, false, w);
                let mut small = Canvas::default();
                assert_eq!(canvas_init(&mut small, w, w * PAGE_H / PAGE_W), 0);
                canvas_downsample_keep_lines(&mut small, &c, 0.6);
                let mut thick = std::collections::BTreeSet::new();
                for (word, b) in &d.blocks[1..] {
                    // (down the middle of the heading's line)
                    let (x, y) = ((b.x + b.w / 2) * w / PAGE_W, (b.y + RULE) * w / PAGE_W);
                    let n = (y - 4..y + 8).filter(|y| small.px[(y * small.stride + x) as usize] < 128).count();
                    assert!(n > 0, "{word}");
                    thick.insert(n);
                }
                // (at other sizes one can be a pixel more than another, but never half of it)
                let (least, most) = (*thick.first().unwrap(), *thick.last().unwrap());
                assert!(least >= 2 && most - least <= !matches!(w, 1304 | 1320) as usize, "{theme:?} at {w}: {thick:?}");
            }
        }
    }

    // The typed line is as large as it goes on one line.
    #[test]
    fn the_typed_line_is_read_before_the_captions() {
        let (mut p, parts) = full();
        p.theme = UiTheme::Classic.spec().id.into();
        let (_, d) = draw(&p, &parts, false);
        let caption = ui_in_look(UiTheme::Classic, None, 300.0, || font_measure(FontFace::Regular, spec().page_caption, &p.line));
        let head = block(&d, MASTHEAD);
        let line = words_in(&d, head).into_iter().last().unwrap();
        assert!(line.w > caption && line.w <= head.w, "{line:?}, {caption} as a caption");
        // (and a long one is whole all the same)
        let long = Profile { line: "Sixty characters of what one does, and where, and with whom.".into(), ..p };
        assert!(words_in(&draw(&long, &parts, false).1, head).into_iter().last().unwrap().w <= head.w);
    }

    // Nothing of ours is cut short in English, in any look; the l10n runs ask the same of the other languages.
    #[test]
    fn no_label_is_cut() {
        thread_local!(static CUT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) });
        let (mut p, parts) = full();
        for theme in UiTheme::ALL {
            p.theme = theme.spec().id.into();
            for l in &LAYOUTS {
                p.layout = l.id.into();
                for (p, parts) in [(&p, &parts), (&Profile { blocks: p.blocks.clone(), theme: p.theme.clone(), layout: p.layout.clone(), ..Profile::default() }, &ProfileParts::default())] {
                    assert_eq!(font_init(), 0);
                    font_set_overflow_hook(Some(|t, need, have| CUT.with(|c| c.borrow_mut().push(format!("{t}: {need} in {have}")))));
                    draw(p, parts, false);
                    font_set_overflow_hook(None);
                    CUT.with(|c| assert!(c.borrow().is_empty(), "{theme:?} {}: {:?}", l.id, c.borrow()));
                }
            }
        }
    }

    // A first page is the masthead, the ledger, the stamps and the shelf, each saying what will be there; a visitor sees none
    // of that, and what is below moves up.
    #[test]
    fn an_empty_block_speaks_to_its_owner_alone() {
        let none = ProfileParts::default();
        // (nothing was counted and nothing is being counted: there is no ledger either)
        let (_, d) = draw(&Profile::default(), &none, false);
        assert_eq!(words_of(&d), [MASTHEAD, "stamps", "shelf"]);
        let numbers = Some(Numbers { notebooks: 1, ..Numbers::default() });
        let first = Profile { numbers, ..Profile::default() };
        assert_eq!(words_of(&draw(&first, &none, false).1), [MASTHEAD, "ledger", "stamps", "shelf"]);
        let (c, d) = draw(&first, &none, true);
        assert_eq!(words_of(&d), [MASTHEAD, "ledger"]);
        // (no plate, no name asked for, no rule to write on)
        assert!(!dark(&c, rect_inflate(d.blocks[0].1, -4)));
        assert_eq!(d.asks, []);

        let (mut p, mut parts) = full();
        parts.works = Default::default();
        for l in &LAYOUTS {
            p.layout = l.id.into();
            let (mine, theirs) = (draw(&p, &parts, false).1, draw(&p, &parts, true).1);
            assert!(words_of(&mine).contains(&"featured") && !words_of(&theirs).contains(&"featured"), "{}", l.id);
            // (as if the block had never been put on the page)
            let without = Profile { blocks: all_blocks("ledger stamps shelf note"), ..p.clone() };
            assert_eq!(theirs, draw(&without, &parts, false).1, "{}", l.id);
        }
        p.blocks = all_blocks("");
        assert_eq!(words_of(&draw(&p, &parts, false).1), [MASTHEAD]);
        // a block this version has no drawing for is not there, and is no block left off
        p.blocks = all_blocks("guestbook shelf");
        let d = draw(&p, &parts, false).1;
        assert_eq!((words_of(&d), d.left_off.len()), (vec![MASTHEAD, "shelf"], 0));
    }

    #[test]
    fn the_ledger_says_what_is_known() {
        let (mut p, parts) = full();
        let lines = |p: &Profile, counting: bool| {
            let v = View { profile: p, parts: &parts, covers: &p.covers, counting, books: Some(12), visitor: false, shown_w: PAGE_W };
            facts(&v).into_iter().map(|f| format!("{}: {}", f.label, f.value.join(", "))).collect::<Vec<_>>()
        };
        let known = [
            "Favorite tool: Fineliner", "Strokes: 1,128,400", "Pages: 11,212", "Notebooks: 137", "Mostly: writing 61, marked up 22, pixel art 9", "Since: September 2025",
        ];
        assert_eq!(lines(&p, false), known);
        // (while they are counted again the last ones stand)
        assert_eq!(lines(&p, true), known);
        p.hide = vec!["strokes".into(), "mostly".into(), "stars".into()];
        assert_eq!(lines(&p, false).len(), 4);
        p.numbers = None;
        assert_eq!(lines(&p, false), ["Notebooks: 12", "Since: September 2025"]);
        // (how many notebooks there are is known before their ink is counted)
        assert_eq!(lines(&p, true), ["Favorite tool: Counting...", "Pages: Counting...", "Notebooks: 12", "Since: September 2025"]);
        // a library with no ink in it has no pen of its own and is for nothing yet
        p = Profile { numbers: Some(Numbers::default()), ..Profile::default() };
        assert_eq!(lines(&p, false), ["Strokes: 0", "Pages: 0", "Notebooks: 0"]);
        assert_eq!([0, 999, 1000, 1_000_000, 12_345_678].map(count_text), ["0", "999", "1,000", "1,000,000", "12,345,678"]);
    }

    // The rows the ledger is given hold it whole in every face, a pen with a long name and its shares each on two lines; and
    // a line whose last share went has no comma after it, nor a place kept for one.
    #[test]
    fn the_ledger_has_a_row_for_each_line() {
        let (mut p, parts) = full();
        assert_eq!(font_init(), 0);
        let families = (0..FONT_FAMILIES.len()).map(Some);
        for family in std::iter::once(None).chain(families) {
            for theme in UiTheme::ALL {
                for pen in (0..TOOL_COUNT as i32).map(ToolKind) {
                    p.numbers = Some(Numbers { pen: Some(pen.0), kinds: [739, 0, 267, 109, 97], ..Numbers::default() });
                    let v = View { profile: &p, parts: &parts, covers: &p.covers, counting: false, books: None, visitor: false, shown_w: PAGE_W };
                    ui_in_look(theme, family, 300.0, || {
                        for w in [620, 776, 1632] {
                            let (f, rows) = (facts(&v), ledger_rows(&v, w) as usize - 1);
                            let columns = ledger_columns(f.len(), w);
                            let set = ledger_set(&f, columns[0].2, body_px(), spec().page_caption);
                            for (lines, ..) in columns {
                                let takes: usize = set.values[lines].iter().map(Vec::len).sum();
                                assert!(takes <= rows, "{theme:?} {family:?} {w}: {} takes {takes} of {rows}", f[0].value[0]);
                            }
                        }
                    });
                }
            }
        }
        // (six rows for seven lines: the second one of the shares goes)
        let (p, parts) = full();
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 700, 800), 0);
        let v = View { profile: &p, parts: &parts, covers: &p.covers, counting: false, books: None, visitor: false, shown_w: PAGE_W };
        ui_in_look(UiTheme::Classic, None, 300.0, || {
            assert_eq!(ledger_set(&facts(&v), 620, body_px(), spec().page_caption).values[4].len(), 2);
            canvas_fill(&mut c, Rect::new(0, 0, 700, 800), 255);
            let mut d = Draw { c: &mut c, v: &v, words: Vec::new(), pictures: Vec::new(), asks: Vec::new(), body: body_px(), caption: spec().page_caption };
            ledger_draw(&mut d, Rect::new(0, 0, 620, 7 * ROW));
            assert_eq!(d.words.len(), 6);
        });
        // (a figure's last stroke ends in the last px of the line, a little white after it at the most)
        assert!(dark(&c, Rect::new(608, 5 * ROW, 12, ROW - 14)), "the shares end before the edge");
    }

    // Every mark has a picture of its own and an id once; of more than there is room for, the last ones earned are shown; one
    // this version does not know is not.
    #[test]
    fn the_marks_shown_are_the_last_ones_earned() {
        for (i, m) in MARKS.iter().enumerate() {
            assert!(m.seal.iter().all(|r| r.len() == SEAL_PICTURE && r.bytes().all(|b| b == b'#' || b == b'.')), "{}", m.id);
            assert!(MARKS[..i].iter().all(|o| o.id != m.id && o.seal != m.seal && o.name != m.name), "{}", m.id);
        }
        // (and each name goes under its seal at the caption's size, in every theme)
        assert_eq!(font_init(), 0);
        for theme in UiTheme::ALL {
            ui_in_look(theme, None, 300.0, || {
                let wide = |m: &Mark| font_measure(FontFace::Regular, spec().page_caption, m.name);
                assert!(MARKS.iter().all(|m| wide(m) <= SEAL_CELL), "{theme:?}: {:?}", MARKS.iter().map(wide).collect::<Vec<_>>());
            });
        }
        let (mut p, parts) = full();
        let seals = |p: &Profile| draw(p, &parts, false).1.words.iter().filter(|w| (w.w, w.h) == (SEAL_SIDE, SEAL_SIDE)).count();
        // (nine marks, two lines of two)
        assert_eq!(seals(&p), 4);
        let shown = draw(&p, &parts, false).0;
        p.stamps.drain(..5);
        assert_eq!(draw(&p, &parts, false).0.px, shown.px);
        p.stamps = vec![Earned::new("walked-home", None), Earned::new("every-pen", None)];
        assert_eq!(seals(&p), 1);
    }

    // A sticker goes where it was put; over words it slides to the nearest free place along its margin; with none near it is
    // not drawn, and neither is one whose block or picture is not there.
    #[test]
    fn a_sticker_never_covers_a_word() {
        let (mut p, parts) = full();
        p.layout = "two".into();
        let at = |p: &Profile| draw(p, &parts, false).1;
        assert_eq!(at(&p).stickers, [(1, Rect::new(PAGE_W - 112 - 65, PAGE_H - 112 - 65, 130, 130))]);
        for theme in UiTheme::ALL {
            p.theme = theme.spec().id.into();
            for (dx, dy) in [(0, 0), (300, 90), (500, 300), (150, 700), (900, 200)] {
                for (w, _) in [("ledger", 0), ("stamps", 0), ("featured", 0), ("shelf", 0), ("note", 0), (MASTHEAD, 0), (SHEET, 0)] {
                    p.stickers = vec![StickerPlace::new(1, w, Corner::TopLeft, dx, dy, 100), StickerPlace::new(2, w, Corner::TopLeft, dx + 50, dy, 100)];
                    let d = at(&p);
                    assert_eq!(d.stickers.len() + d.lost.len(), 2);
                    for (i, (_, r)) in d.stickers.iter().enumerate() {
                        assert!(rect_contains_rect(Rect::new(0, 0, PAGE_W, PAGE_H), *r), "{r:?}");
                        assert!(d.words.iter().all(|o| !rect_overlaps(*o, *r)), "{theme:?} {w} {dx} {dy}: {r:?}");
                        assert!(d.stickers[..i].iter().all(|o| !rect_overlaps(o.1, *r)));
                    }
                }
            }
        }
        // (one put over the sheet's edge, or past it, is at the edge)
        p.stickers = vec![StickerPlace::new(1, SHEET, Corner::TopRight, 0, 900, 100), StickerPlace::new(2, SHEET, Corner::BottomRight, 400, 400, 100)];
        let d = at(&p);
        assert_eq!(d.stickers.iter().map(|(n, r)| (*n, r.x + r.w)).collect::<Vec<_>>(), [(1, PAGE_W), (2, PAGE_W)]);
        assert_eq!(d.stickers[1].1.y + d.stickers[1].1.h, PAGE_H);
        p.stickers = vec![StickerPlace::new(1, "guestbook", Corner::TopLeft, 0, 0, 100), StickerPlace::new(5, SHEET, Corner::TopLeft, 900, 900, 100)];
        let d = at(&p);
        assert_eq!((d.stickers, d.lost), (vec![], vec![1, 5]));
    }

    /// Drawn again after a change that is none of its ink's, the page takes the ink as it was drawn: the same page, and no
    /// brush is moved. Other ink, or the same at another size, is drawn.
    #[test]
    fn ink_that_did_not_change_is_not_drawn_again() {
        let (mut p, mut parts) = full();
        ink_pictures_forget();
        let inks = || INKS.with(|i| i.borrow().iter().map(|i| i.1.clone()).collect::<Vec<_>>());
        draw(&p, &parts, false);
        let was = inks();
        assert!(was.len() >= 5, "{}", was.len());
        p.paper = "graph".into();
        let again = draw(&p, &parts, false).0;
        assert!(inks().len() == was.len() && inks().iter().all(|i| was.iter().any(|w| Rc::ptr_eq(i, w))));
        ink_pictures_forget();
        assert!(draw(&p, &parts, false).0.px == again.px);
        // (one point of one stroke)
        let was = inks();
        parts.note.as_mut().unwrap().strokes[0].pts[1].y -= 40.0;
        let other = draw(&p, &parts, false).0;
        assert_eq!(inks().iter().filter(|i| !was.iter().any(|w| Rc::ptr_eq(i, w))).count(), 1);
        ink_pictures_forget();
        assert!(draw(&p, &parts, false).0.px == other.px && other.px != again.px);
        for w in 0..100 {
            ink_picture(parts.note.as_ref().unwrap(), 1.0, 100 + w, 300);
        }
        assert_eq!(inks().len(), INKS_MAX);
    }

    // A theme and a font this version lacks, and a drawing too large to be one: the page is drawn all the same.
    #[test]
    fn what_is_not_known_does_not_stop_the_page() {
        let (mut p, mut parts) = full();
        p.theme = "neon".into();
        p.font = "lost".into();
        p.layout = "spiral".into();
        p.paper = "clouds".into();
        assert_eq!(profile_look(&p), (UiTheme::default(), None));
        parts.note = Some(Group { w: 60_000, h: 60_000, ..ink(100, 100) });
        parts.works[0] = Some(Art::Ink(Group { w: 0, h: 5, ..ink(100, 100) }));
        assert_eq!(draw(&p, &parts, false).1.blocks.len(), 6);
    }
}
