//! Grimacs's start screen (Rust only, Grimacs, issue #492): the dashboard, drawn on a character grid, and the
//! launcher's icon. Owned by lane L3, which writes the dashboard; L0 gives it the banner and the icon.
#![allow(dead_code)]

use crate::appicon::IconImage;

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

/// The launcher's icon (the All apps page's Grimacs): the banner's "G" (columns 0 to 7 of rows 0 to 4), each cell
/// one unit wide and two tall (8 x 10 units), scaled by a whole number of pixels a unit and centred in a white
/// square of `px` a side.
pub fn grimacs_icon(px: u16) -> IconImage {
    let side = px.max(1) as usize;
    let mut gray = vec![255u8; side * side];
    let (cols, rows) = (8usize, 5usize);
    let unit = (side / (rows * 2)).min(side / cols).max(1);
    let (gw, gh) = (cols * unit, rows * 2 * unit);
    let (x0, y0) = (side.saturating_sub(gw) / 2, side.saturating_sub(gh) / 2);
    for (r, line) in BANNER.iter().take(rows).enumerate() {
        for (c, ch) in line.chars().take(cols).enumerate() {
            let (top, bottom) = banner_cell(ch);
            for (half, g) in [(0, top), (1, bottom)] {
                if g == 255 {
                    continue;
                }
                let y = y0 + (r * 2 + half) * unit;
                let x = x0 + c * unit;
                for yy in y..(y + unit).min(side) {
                    for xx in x..(x + unit).min(side) {
                        gray[yy * side + xx] = g;
                    }
                }
            }
        }
    }
    IconImage { w: side as u16, h: side as u16, gray }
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
    fn the_icon_is_the_banners_g() {
        let i = grimacs_icon(128);
        assert_eq!((i.w, i.h, i.gray.len()), (128, 128, 128 * 128));
        // 12 px a unit: 96 x 120 px, 16 px from the left and 4 from the top
        let at = |ux: usize, uy: usize| i.gray[(4 + uy * 12 + 6) * 128 + 16 + ux * 12 + 6];
        // row 0, "  ▄████ ": the third cell's bottom half black, its top white; the eighth white
        assert_eq!((at(2, 0), at(2, 1), at(3, 0), at(7, 0)), (255, 0, 0, 255));
        // row 1, " ██▒ ▀█▒": a gray cell, then a top half
        assert_eq!((at(3, 2), at(3, 3), at(5, 2), at(5, 3)), (0x80, 0x80, 0, 255));
        // row 3, "░▓█  ██▓": the lightest and darkest grays
        assert_eq!((at(0, 6), at(1, 6)), (0xC0, 0x40));
        // the margins are white
        assert!(i.gray[..4 * 128].iter().all(|&g| g == 255));
        assert_eq!(i.gray[64 * 128 + 5], 255);
        // tiny and huge squares still make a square
        let t = grimacs_icon(4);
        assert_eq!((t.w, t.h, t.gray.len()), (4, 4, 16));
        assert_eq!(grimacs_icon(0).gray.len(), 1);
    }
}
