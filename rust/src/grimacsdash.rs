//! Grimacs's start screen (Rust only, Grimacs, issue #492): the dashboard, drawn on a character grid, and the
//! launcher's icon, the Hungry Tome (docs/GRIMACS.md, section 2).
//!
//! - The banner: BANNER's 9 rows of 63 cells drawn as pixel cells (never font glyphs: the block characters are not in
//!   the embedded font), a cell `min(24 px, width / 63)` wide and twice as tall, centred; then "G R I M A C S" in
//!   bold, the four items (the label in bold padded to 30 columns, its keys in gray, the fixed face), the line with
//!   the packages installed and the time Grimacs took to start, and the feather at the foot.
//! - The layout is one function of the area (dash_layout), so drawing, taps and the fit test agree. Gaps shrink
//!   before anything is cut; the whole is centred both ways.
//! - Moving the selection redraws two item rows (fast, then a grayscale settle); the banner is never refreshed fast,
//!   which would turn its grays black.

use crate::appicon::IconImage;
use crate::prelude::*;

/// How many items the dashboard lists.
pub const DASH_ITEMS: usize = 5;
/// The feather (md-feather), the footer's glyph.
pub const FEATHER: u32 = 0xF06D3;
/// The items' labels are padded to this many columns before their keys.
const LABEL_COLS: usize = 30;

/// The dashboard's banner: 9 rows of 63 cells (each row padded with spaces to 63), drawn as pixel cells, never with
/// font glyphs (the block characters are not in the embedded font): `█` black, `▀` its top half black, `▄` its
/// bottom half black, `▓` gray 0x40, `▒` gray 0x80, `░` gray 0xC0, a space white. A cell is twice as tall as it is
/// wide.
pub const BANNER: [&str; 9] = [
    "  ▄████   ██▀███    ██▓  ███▄ ▄███▓ ▄▄▄       ▄████▄    ██████ ",
    " ██▒ ▀█▒ ▓██ ▒ ██▒ ▓██▒ ▓██▒▀█▀ ██▒▒████▄    ▒██▀ ▀█  ▒██    ░ ",
    "▒██░▄▄▄░ ▓██ ░▄█ ▒ ▒██▒ ▓██    ▓██░▒██  ▀█▄  ▒▓█    ▄ ░ ▓██▄▄  ",
    "░▓█  ██▓ ▒██▀▀█▄   ░██░ ▒██    ▒██ ░██▄▄▄▄██ ▒▓▓▄ ▄██▒  ▒   ██▒",
    "░▒▓███▀▒ ░██▓ ▒██▒ ░██░ ▒██▒   ░██▒ ▓█   ▓██▒▒ ▓███▀ ░▒██████▒▒",
    " ░▒   ▒  ░ ▒▓ ░▒▓░ ░▓   ░ ▒░   ░  ░ ▒▒   ▓▒█░░ ░▒ ▒  ░▒ ▒▓▒ ▒ ░",
    "  ░   ░    ░▒ ░ ▒░  ▒ ░ ░  ░      ░  ▒   ▒▒ ░  ░  ▒   ░ ░▒  ░ ░",
    "░ ░   ░    ░░   ░   ▒ ░ ░      ░     ░   ▒   ░        ░  ░  ░  ",
    "      ░     ░       ░          ░         ░  ░░ ░            ░  ",
];

/// The gray of each half of a banner cell (top, bottom).
pub fn banner_cell(c: char) -> (u8, u8) {
    match c {
        '█' => (0, 0),
        '▀' => (0, 255),
        '▄' => (255, 0),
        '▓' => (0x40, 0x40),
        '▒' => (0x80, 0x80),
        '░' => (0xC0, 0xC0),
        _ => (255, 255),
    }
}

/// The launcher's icon (the All apps page's Grimacs), the Hungry Tome: a horned book opened like a mouth, one eye
/// on its upper cover, its pages for teeth. TOME holds the left half of a 24 x 24 grid; the right half is its mirror.
/// A cell is a whole number of pixels when the square is 24 px or more, centred in a white square of `px` a side;
/// below that the grid is sampled.
const TOME: [&str; 24] = [
    "............",
    ".KK.........",
    ".KHK........",
    "..KHK.......",
    "..KHHK......",
    "...KHKKKKKKK",
    "..KPPPPPPPPP",
    "..KPGGGGGGGG",
    "..KPGPPPPKKK",
    "..KPGPPPKWWY",
    "..KPGPPKWWYK",
    "..KPGPPPKWWY",
    "..KPGPPPPKKK",
    "..KPGGGGGGGG",
    "..KKKKKKKKKK",
    "..KTTTTTTTTT",
    "..KTMTMTMTMT",
    "..KMMMMMMMBB",
    "..KMTMTMTMBB",
    "..KTTTTTTTTT",
    "..KKKKKKKKKK",
    "..KPGGGGGGGG",
    "..KPPPPPPPPP",
    "...KKKKKKKKK",
];

/// A TOME cell's gray: outline, horns, cover, gilt, eye, iris, teeth, mouth, ribbon; anything else white.
fn tome_gray(c: u8) -> u8 {
    match c {
        b'K' => 0,
        b'H' => 0xE0,
        b'P' => 0x60,
        b'G' => 0xD0,
        b'W' => 0xFF,
        b'Y' => 0xA0,
        b'T' => 0xF0,
        b'M' => 0x20,
        b'B' => 0x80,
        _ => 0xFF,
    }
}

/// TOME's cell at column `c` (0..24) of row `r`, the right half mirrored.
fn tome_cell(c: usize, r: usize) -> u8 {
    let row = TOME[r].as_bytes();
    row[if c < 12 { c } else { 23 - c }]
}

/// The Hungry Tome in a white square of `px` a side (TOME's comment).
pub fn grimacs_icon(px: u16) -> IconImage {
    let side = px.max(1) as usize;
    let mut gray = vec![255u8; side * side];
    let box_ = if side >= 24 { side / 24 * 24 } else { side };
    let o = (side - box_) / 2;
    for y in 0..box_ {
        for x in 0..box_ {
            gray[(o + y) * side + o + x] = tome_gray(tome_cell(x * 24 / box_, y * 24 / box_));
        }
    }
    IconImage { w: side as u16, h: side as u16, gray }
}

/// The dashboard's item `i`: its label (translated) and its keys.
pub fn dash_item(i: usize) -> (&'static str, &'static str) {
    match i {
        // TRANSLATORS: an item of Grimacs's start screen (the dashboard), in the fixed face, padded to 30 columns before
        // its keys: opens a notebook ("project"). Keep it under 30 characters.
        0 => (tr("Open project"), "C-x p p"),
        // TRANSLATORS: an item of Grimacs's start screen: go to a place bookmarked in a note. Keep it under 30
        // characters.
        1 => (tr("Jump to bookmark"), "C-x r b"),
        // TRANSLATORS: an item of Grimacs's start screen: the notes and notebooks opened last. Keep it under 30
        // characters (31 fit, a key's room after it).
        2 => (tr("Recently opened files"), "M-x recentf"),
        // TRANSLATORS: an item of Grimacs's start screen (Emacs starter kits' words): opens Grimacs's init file, its
        // configuration. Keep it under 30 characters.
        3 => (tr("Open private configuration"), "C-c I"),
        // TRANSLATORS: an item of Grimacs's start screen: opens Grimacs's guide, a quickstart (its keys, packages and
        // init file recipes). Keep it under 30 characters.
        _ => (tr("Guide and quickstart"), "C-h t"),
    }
}

/// The line under the items: the packages installed (apps and widgets of the Package Store) and the seconds
/// Grimacs took from its enter to its first dashboard drawn.
pub fn dash_info(packages: usize, secs: f64) -> String {
    // TRANSLATORS: the line under Grimacs's start screen's items (a joke on Emacs's start line: the count is the
    // real number of Package Store apps and widgets installed, the time the real one): %d the count, %s the seconds
    // ("0.042"). One line of about 1500 px at 44 px in the fixed face.
    let f = ng_("%d package installed. Grimacs started in %s seconds.", "%d packages installed. Grimacs started in %s seconds.", packages as i64);
    cformat!(f, packages as i32, format!("{secs:.3}").as_str())
}

/// Where the dashboard's parts are in `area`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DashLayout {
    pub cell: i32,
    pub banner: Rect,
    pub title: Rect,
    pub items: [Rect; DASH_ITEMS],
    pub info: Rect,
    pub footer: Rect,
    /// the height everything takes (at most the area's when it fits)
    pub need: i32,
}

/// The text size of the items and the line under them.
fn dash_px() -> f32 {
    ui_text_size()
}

/// The dashboard laid out in `area`: the banner's cells, then the title, the items, the line and the feather, the
/// gaps between them shrinking (to 8 px) when the area is short, the whole centred both ways.
pub fn dash_layout(area: Rect) -> DashLayout {
    let px = dash_px();
    let lh = (px * 1.6) as i32;
    let th = (px * 1.25 * 1.6) as i32;
    let fh = ui_px(96.0);
    // (the banner's cells as wide as the area lets them be, and short enough to leave the rest its smallest gaps: a
    // short screen sideways)
    let rest = th + (DASH_ITEMS as i32 + 1) * lh + fh + 6 * ui_px(8.0);
    let cell = ui_px(24.0).min(area.w / 63).min((area.h - rest) / 18).max(1);
    let (bw, bh) = (63 * cell, 9 * 2 * cell);
    let fixed = bh + th + DASH_ITEMS as i32 * lh + lh + fh;
    let gap = ((area.h - fixed) / 6).clamp(ui_px(8.0), ui_px(56.0));
    let need = fixed + 6 * gap;
    let y0 = area.y + ((area.h - need) / 2).max(0);
    let cx = area.x + area.w / 2;
    let col = font_measure(FontFace::Fixed, px, "M").max(1);
    let iw = (((LABEL_COLS + 17) as i32) * col).min(area.w);
    let ix = cx - iw / 2;
    let banner = Rect::new(cx - bw / 2, y0, bw, bh);
    let title = Rect::new(area.x, banner.y + bh + gap, area.w, th);
    let mut items = [RECT_EMPTY; DASH_ITEMS];
    let mut y = title.y + th + gap;
    for it in items.iter_mut() {
        *it = Rect::new(ix, y, iw, lh);
        y += lh;
    }
    let info = Rect::new(area.x, y + 2 * gap, area.w, lh);
    let footer = Rect::new(cx - fh / 2, info.y + lh + 2 * gap, fh, fh);
    DashLayout { cell, banner, title, items, info, footer, need }
}

/// The banner's cells drawn in `r` (each `cell` wide, twice as tall): black, gray or white halves.
fn draw_banner(c: &mut Canvas, r: Rect, cell: i32) {
    for (row, line) in BANNER.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let (top, bottom) = banner_cell(ch);
            for (half, g) in [(0, top), (1, bottom)] {
                if g != 255 {
                    canvas_fill(c, Rect::new(r.x + col as i32 * cell, r.y + (row as i32 * 2 + half) * cell, cell, cell), g);
                }
            }
        }
    }
}

/// Item `i` drawn in its row (cleared first): the label in bold, its keys in gray at column 31 (or a space after a
/// longer label), inverse when `selected`.
pub fn dash_draw_item(c: &mut Canvas, r: Rect, i: usize, selected: bool) {
    canvas_fill(c, r, 255);
    let px = dash_px();
    let (label, keys) = dash_item(i);
    let col = font_measure(FontFace::Fixed, px, "M").max(1);
    let lw = font_measure(FontFace::FixedBold, px, label).max(LABEL_COLS as i32 * col);
    let pad = col / 2;
    font_draw_left(c, FontFace::FixedBold, px, Rect::new(r.x + pad, r.y, lw, r.h), label, 0);
    let kx = r.x + pad + lw + col;
    font_draw_left(c, FontFace::Fixed, px, Rect::new(kx, r.y, (r.x + r.w - kx).max(0), r.h), keys, 0x50);
    if selected {
        canvas_invert(c, r);
    }
}

/// The whole dashboard drawn in `area` (cleared first): the banner, the title, the items (`sel` inverse), the line
/// `info` and the feather.
pub fn dash_draw(c: &mut Canvas, area: Rect, sel: Option<usize>, info: &str) -> DashLayout {
    let l = dash_layout(area);
    // (inside the caller's clip too: an overlay gone draws again only what it covered, #606)
    let outer = c.clip;
    canvas_fill(c, area, 255);
    canvas_set_clip(c, rect_intersect(area, outer));
    draw_banner(c, l.banner, l.cell);
    let px = dash_px();
    font_draw_centered(c, FontFace::Bold, px * 1.25, l.title, "G R I M A C S", 0);
    for i in 0..DASH_ITEMS {
        dash_draw_item(c, l.items[i], i, sel == Some(i));
    }
    font_draw_centered(c, FontFace::Fixed, px * 0.8, l.info, info, 0x70);
    font_with_icon_side_max(l.footer.w, || font_draw_icon(c, FontFace::Regular, FEATHER, l.footer, 0));
    c.clip = outer;
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_banner_row_is_63_cells() {
        for (i, row) in BANNER.iter().enumerate() {
            assert_eq!(row.chars().count(), 63, "row {i}");
            assert!(row.chars().all(|c| " █▀▄▓▒░".contains(c)), "row {i}");
        }
    }

    #[test]
    fn the_icon_is_the_hungry_tome() {
        let i = grimacs_icon(128);
        assert_eq!((i.w, i.h, i.gray.len()), (128, 128, 128 * 128));
        // 5 px a cell: 120 px, 4 from each edge; `at` reads a cell's middle
        let at = |c: usize, r: usize| i.gray[(4 + r * 5 + 2) * 128 + 4 + c * 5 + 2];
        // a horn, the cover, the gilt, the eye's white, iris and pupil
        assert_eq!((at(2, 2), at(21, 2), at(3, 8), at(4, 8)), (0xE0, 0xE0, 0x60, 0xD0));
        assert_eq!((at(8, 10), at(10, 10), at(11, 10), at(12, 10)), (0xFF, 0xA0, 0, 0));
        // the teeth, the mouth, the ribbon
        assert_eq!((at(5, 15), at(5, 17), at(11, 17), at(12, 18)), (0xF0, 0x20, 0x80, 0x80));
        // the grid is its own mirror
        for r in 0..24 {
            for c in 0..12 {
                assert_eq!(at(c, r), at(23 - c, r), "cell {c},{r}");
            }
        }
        // the margins and the corners are white
        assert!(i.gray[..4 * 128].iter().all(|&g| g == 255));
        assert_eq!((at(0, 0), at(23, 23)), (255, 255));
        // tiny and huge squares still make a square
        let t = grimacs_icon(4);
        assert_eq!((t.w, t.h, t.gray.len()), (4, 4, 16));
        assert_eq!(grimacs_icon(0).gray.len(), 1);
        assert_eq!(grimacs_icon(1000).gray.len(), 1000 * 1000);
    }

    // The cells: black, half black (top, bottom), the three grays, white.
    #[test]
    fn the_banner_cell_mapping() {
        assert_eq!(banner_cell('█'), (0, 0));
        assert_eq!(banner_cell('▀'), (0, 255));
        assert_eq!(banner_cell('▄'), (255, 0));
        assert_eq!(banner_cell('▓'), (0x40, 0x40));
        assert_eq!(banner_cell('▒'), (0x80, 0x80));
        assert_eq!(banner_cell('░'), (0xC0, 0xC0));
        assert_eq!(banner_cell(' '), (255, 255));
    }

    // The dashboard fits the body of Grimacs's frame upright and sideways at the Scribe's and the Manta's sizes and
    // at the smallest Grimoire draws (1404x1872), in Gothic and in Classic: everything inside the area, the banner 63
    // cells of at most 24 px, the items' keys after their labels, nothing overlapping.
    #[test]
    fn the_dashboard_fits_scribe_and_manta_both_ways_in_both_themes() {
        assert_eq!(font_init(), 0);
        ui_init(300.0);
        let was = ui_theme();
        for theme in [UiTheme::Gothic, UiTheme::Classic] {
            ui_set_theme(theme);
            for (w, h) in [(1860, 2480), (2480, 1860), (1920, 2560), (2560, 1920), (1404, 1872), (1872, 1404)] {
                let f = crate::grimacs::grimacs_frame(w, h, h);
                let l = dash_layout(f.body);
                let what = format!("{theme:?} {w}x{h}");
                assert!(l.need <= f.body.h, "{what}: {} > {}", l.need, f.body.h);
                assert!(l.cell <= 24 && l.cell >= 1 && l.banner.w == 63 * l.cell && l.banner.h == 18 * l.cell, "{what}");
                for r in [l.banner, l.title, l.info, l.footer].iter().chain(l.items.iter()) {
                    assert!(rect_contains_rect(f.body, *r), "{what}: {r:?} outside {:?}", f.body);
                }
                assert!(l.title.y >= l.banner.y + l.banner.h && l.items[0].y >= l.title.y + l.title.h, "{what}");
                assert!(l.info.y >= l.items[DASH_ITEMS - 1].y + l.items[DASH_ITEMS - 1].h && l.footer.y >= l.info.y + l.info.h, "{what}");
                let px = dash_px();
                for i in 0..DASH_ITEMS {
                    let (label, keys) = dash_item(i);
                    let col = font_measure(FontFace::Fixed, px, "M");
                    let need = col / 2 + font_measure(FontFace::FixedBold, px, label).max(30 * col) + col + font_measure(FontFace::Fixed, px, keys);
                    assert!(need <= l.items[i].w, "{what}: item {i} needs {need} of {}", l.items[i].w);
                }
                assert!(font_measure(FontFace::Fixed, px * 0.8, &dash_info(12, 0.042)) <= l.info.w, "{what}");
            }
        }
        ui_set_theme(was);
    }

    // The line under the items: one package or many, the seconds to three places.
    #[test]
    fn the_init_info_line() {
        assert_eq!(dash_info(1, 0.0421), "1 package installed. Grimacs started in 0.042 seconds.");
        assert_eq!(dash_info(3, 1.5), "3 packages installed. Grimacs started in 1.500 seconds.");
    }
}
