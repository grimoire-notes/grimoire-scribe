// test_pixel_fonts.rs: fonts drawn in whole blocks (#628; DESIGN.md, Pixel fonts).
mod fontfix;
mod testlib;
#[path = "theme_values/retro.rs"]
mod values;

use fontfix::*;
use grimoire::fontcheck::*;
use grimoire::prelude::*;
use std::rc::Rc;
use testlib::*;

fn crc(data: &[u8], crc: u32) -> u32 {
    let mut c = !crc;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// A checked font's face, as userfonts.rs makes one of a file that passed.
fn face(data: Vec<u8>, bold: bool) -> SafeFace {
    let facts = facts_in_process(&data).expect("the font passes");
    SafeFace::new(Rc::new(data), Rc::new(facts), bold).expect("the face is made")
}

/// The same at a scale of its own. The check fits a font's scale to every text of the app (fontcheck.rs, fit_strings), so
/// that a new text can move it; the test fonts are at its least whatever the texts, and Literata is not.
fn face_at(data: Vec<u8>, scale_pm: i32) -> SafeFace {
    let mut facts = facts_in_process(&data).expect("the font passes");
    facts.scale_pm = scale_pm;
    SafeFace::new(Rc::new(data), Rc::new(facts), false).expect("the face is made")
}

// ---- a font without a grid ----

/// The owner's fonts without a grid, as tests/fixtures/fonts has them: overprinted, with a Bold file, with a weight
/// axis, as CFF.
fn ordinary() -> Vec<(&'static str, OwnFont)> {
    let latin = || ttf(&test_font_latin1("Regular", 400));
    vec![
        ("overprint", OwnFont { regular: face(latin(), false), bold: None }),
        ("a Bold file", OwnFont { regular: face(latin(), false), bold: Some(face(ttf(&test_font("Bold", 700)), false)) }),
        ("a weight axis", OwnFont { regular: face(ttf(&test_font_variable()), false), bold: Some(face(ttf(&test_font_variable()), true)) }),
        ("CFF", OwnFont { regular: face(otf(&test_font("Regular", 400), 0, false), false), bold: None }),
        ("Literata", OwnFont { regular: face_at(std::fs::read(format!("{}/../assets/Literata-Regular.ttf", env!("CARGO_MANIFEST_DIR"))).unwrap(), 1110), bold: None }),
    ]
}

// The text of a font without a grid is byte for byte what it was before a font could have one (recorded at
// 65ab28c9 with clang on arm64, as test_font.rs's tables: elsewhere the edges round differently, and only the
// widths below are compared). GRIMOIRE_FONT_CRC=print prints fresh numbers.
fn an_ordinary_font_draws_as_before() {
    let print = std::env::var("GRIMOIRE_FONT_CRC").is_ok_and(|v| v == "print");
    let mut i = 0;
    for (what, font) in ordinary() {
        font_set_theme(UiTheme::Classic);
        font_set_own(Some(font));
        for theme in UiTheme::ALL {
            font_set_theme(theme);
            font_own_follow_theme();
            let (mut c, mut w) = (0u32, 0i64);
            for f in [FontFace::Regular, FontFace::Bold, FontFace::Title, FontFace::Caps, FontFace::Fixed] {
                for px in [9.0, 27.0, 34.0, 44.0, 64.0, 101.5, 150.0] {
                    for s in ["The quick brown fox 0123456789 {x} [y]", "\u{e9}\u{d1}\u{fc}\u{142} \u{3b1} \u{65e5}\u{672c}", "WAVE, To Yo"] {
                        let mut cv = Canvas::default();
                        assert_eq!(canvas_init(&mut cv, 1200, 260), 0);
                        w += font_draw(&mut cv, f, px, 12, 180, s, 0) as i64;
                        w += (font_measure(f, px, s) + 3 * font_ascent(f, px) + 5 * font_descent(f, px)) as i64;
                        w += (font_fit_px(f, px, px / 3.0, s, 300) * 4.0) as i64;
                        c = crc(&cv.px, c);
                    }
                }
            }
            if print {
                println!("    (0x{c:08X}, {w}), // {what}, {theme:?}");
            } else if theme == UiTheme::Retro {
                // (its values are with the rest of Retro's: theme_values/retro.rs)
                values::retro_holds(&format!("an ordinary font, {what}"), [c, w as u32, 0]);
                continue;
            } else {
                check!(w == ORDINARY[i].1);
                check!(!cfg!(all(target_arch = "aarch64", target_vendor = "apple")) || c == ORDINARY[i].0);
            }
            i += 1;
        }
        font_set_theme(UiTheme::Classic);
        font_set_own(None);
    }
    check!(print || i == ORDINARY.len());
}

const ORDINARY: [(u32, i64); 10] = [
    (0x132BE7EC, 158222), // overprint, Gothic
    (0xC4D79342, 158795), // overprint, Classic
    (0x7E2F98D9, 155336), // a Bold file, Gothic
    (0xA6EE35B4, 154466), // a Bold file, Classic
    (0xEFF1BF4D, 155258), // a weight axis, Gothic
    (0x37301220, 154388), // a weight axis, Classic
    (0x496FCDA9, 157978), // CFF, Gothic
    (0xD7F16079, 158468), // CFF, Classic
    (0xEEDD7BF8, 150387), // Literata, Gothic
    (0x4B59B635, 148364), // Literata, Classic
];

// ---- the two pixel families ----

/// A character's bitmap as its font's source (BDF) has it: the row its first line is on (0 stands on the baseline),
/// and its rows from the pen on, a # for each pixel of ink.
type Bits = (char, i32, &'static [&'static str]);

const COZETTE: [Bits; 4] = [
    ('A', 7, &["..###.", ".#...#", ".#...#", ".#...#", ".#####", ".#...#", ".#...#", ".#...#"]),
    ('g', 5, &["..####", ".#...#", ".#...#", ".#...#", ".#...#", "..####", ".....#", ".....#", "..###."]),
    ('i', 7, &["...#..", "......", "..##..", "...#..", "...#..", "...#..", "...#..", "....##"]),
    ('8', 7, &["..###.", ".#...#", ".#...#", "..###.", ".#...#", ".#...#", ".#...#", "..###."]),
];
const CREEP2: [Bits; 4] = [
    ('A', 6, &[".##..", "#..#.", "#..#.", "####.", "#..#.", "#..#.", "#..#."]),
    ('g', 4, &[".###.", "#..#.", "#..#.", "#..#.", ".###.", "...#.", ".##.."]),
    ('i', 6, &[".#...", ".....", "##...", ".#...", ".#...", ".#...", ".##.."]),
    ('8', 6, &[".##..", "#..#.", "#..#.", ".##..", "#..#.", "#..#.", ".##.."]),
];

const PEN: i32 = 60;
const BASE: i32 = 200;

fn drawn(f: FontFace, px: f32, text: &str) -> (Canvas, i32) {
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, 2400, 320), 0);
    let w = font_draw(&mut c, f, px, PEN, BASE, text, 0);
    assert_eq!(w, font_measure(f, px, text), "{text:?} is as wide drawn as measured");
    (c, w)
}

/// The size to ask for that a family is drawn at with k screen pixels a design pixel.
fn px_of(family: &FontFamily, rows: i32, k: i32) -> f32 {
    (k * rows) as f32 / family.scale
}

/// Black and white alone, and some of both.
fn pure(c: &Canvas) -> bool {
    c.px.iter().all(|&v| v == 0 || v == 255) && c.px.contains(&0)
}

// A letter is its source's bitmap, each pixel a square of k screen pixels, on the pen and the baseline.
fn a_letter_is_its_bitmap_in_blocks() {
    ui_set_theme(UiTheme::Classic);
    for (id, cell, table) in [("cozette", (6, 13), COZETTE), ("creep2", (5, 11), CREEP2)] {
        let fam = font_family_find(id.as_bytes()).unwrap();
        font_set_family(fam);
        for k in [1, 3, 4] {
            let px = px_of(&FONT_FAMILIES[fam], cell.1, k);
            for (letter, top, rows) in table {
                let (c, w) = drawn(FontFace::Regular, px, &letter.to_string());
                check!(w == cell.0 * k);
                let mut want = vec![255u8; c.px.len()];
                for (r, row) in rows.iter().enumerate() {
                    for (x, _) in row.char_indices().filter(|p| p.1 == '#') {
                        for dy in 0..k {
                            for dx in 0..k {
                                let (px, py) = (PEN + x as i32 * k + dx, BASE - (top + 1 - r as i32) * k + dy);
                                want[(py * c.stride + px) as usize] = 0;
                            }
                        }
                    }
                }
                if c.px != want {
                    eprintln!("  {id}: {letter} at {k} blocks is not its bitmap");
                }
                check!(c.px == want);
            }
            // its line is its cell
            let below = if id == "cozette" { 3 } else { 2 };
            check!(font_ascent(FontFace::Regular, px) == (cell.1 - below) * k && font_descent(FontFace::Regular, px) == below * k);
        }
    }
    font_set_family(0);
}

/// A line with letters, marks and signs that both families have.
const LINE: &str = "Quick {brown} fox, 0123456789: \u{bf}Se\u{f1}or \u{dc}ber? \u{e9}\u{e0}\u{f4}\u{e7} \u{a9} \u{2014} WAVE (To Yo) \"%&@#\"";

// A whole line in either is pure black and pure white, at every size of the screens and in every face they draw, in
// every theme; its glyphs start on whole blocks, regular and bold.
fn a_line_is_black_and_white() {
    for id in ["cozette", "creep2"] {
        let fam = font_family_find(id.as_bytes()).unwrap();
        for theme in UiTheme::ALL {
            ui_set_theme(theme);
            font_set_theme_family(theme, Some(fam));
            for f in [FontFace::Regular, FontFace::Bold, FontFace::Caps] {
                check!(LINE.chars().all(|c| font_face_has_glyph(f, c as u32)));
                for px in [9.0, 20.0, 27.0, 34.0, 44.0, 55.5, 64.0, 70.4] {
                    let (c, w) = drawn(f, px, LINE);
                    check!(pure(&c));
                    let k = font_ascent(f, px) / if id == "cozette" { 10 } else { 9 };
                    // (Retro draws a font that has no Bold in one weight)
                    let bold = f != FontFace::Regular && theme != UiTheme::Retro;
                    let cell = if id == "cozette" { 6 } else { 5 } + bold as i32;
                    check!(k >= 1 && w == LINE.chars().count() as i32 * cell * k);
                }
            }
            font_set_theme_family(theme, grimoire::store::THEME_FONTS[theme as usize].default);
        }
    }
    ui_set_theme(UiTheme::Classic);
}

/// A character as drawn at k screen pixels a design pixel: its rows from the top of the line down, from two design
/// pixels before the pen on, true for ink. Every block is whole: all ink or none.
fn blocks_of(f: FontFace, px: f32, k: i32, ch: char) -> Vec<Vec<bool>> {
    let (c, w) = drawn(f, px, &ch.to_string());
    check!(pure(&c) || ch == ' ' || ch == '\u{a0}');
    let (up, down) = (font_ascent(f, px) / k, font_descent(f, px) / k);
    let at = |x: i32, y: i32| c.px[(y * c.stride + x) as usize] == 0;
    (0..up + down)
        .map(|r| {
            (0..w / k + 4)
                .map(|x| {
                    let (x0, y0) = (PEN + (x - 2) * k, BASE - (up - r) * k);
                    let ink = at(x0, y0);
                    check!((0..k * k).all(|d| at(x0 + d % k, y0 + d / k) == ink));
                    ink
                })
                .collect()
        })
        .collect()
}

/// Whether a design pixel is a gap that stands: paper between two pixels of ink in its row, and the same in the row
/// over it or under it.
fn standing_gap(m: &[Vec<bool>], x: usize, y: usize) -> bool {
    let gap = |y: usize| m.get(y).is_some_and(|r| x > 0 && x + 1 < r.len() && !r[x] && r[x - 1] && r[x + 1]);
    gap(y) && (gap(y + 1) || (y > 0 && gap(y - 1)))
}

// Neither has a Bold file: bold is the regular printed again one design pixel to the right, but for the gaps that
// stand two rows or more, which move that pixel right and stay open; and the two dots of a letter stay two, as Jersey
// 10's do. A letter of Polish that creep2's bitmaps lack is Terminess Bold's as it is, not printed twice.
fn bold_is_the_regular_overprinted_by_a_design_pixel() {
    ui_set_theme(UiTheme::Classic);
    for (id, rows) in [("cozette", 13), ("creep2", 11)] {
        let fam = font_family_find(id.as_bytes()).unwrap();
        font_set_family(fam);
        for k in [2, 3, 5] {
            let px = px_of(&FONT_FAMILIES[fam], rows, k);
            for ch in '!'..='~' {
                let (r, b) = (blocks_of(FontFace::Regular, px, k, ch), blocks_of(FontFace::Bold, px, k, ch));
                let mut as_said = true;
                for y in 0..r.len() {
                    for x in 1..r[y].len() {
                        let want = (r[y][x] || r[y][x - 1]) && !(standing_gap(&r, x - 1, y));
                        as_said &= b[y][x] == want;
                    }
                }
                if !as_said {
                    eprintln!("  {id}: bold {ch:?} at {k} blocks");
                }
                check!(as_said);
            }
            for ch in ['\u{fc}', '\u{eb}', '\u{d6}'] {
                let dots = |f: FontFace| {
                    let (c, _) = drawn(f, px, &ch.to_string());
                    let y = (0..c.h).find(|&y| c.px[(y * c.stride) as usize..][..c.w as usize].contains(&0)).unwrap();
                    let row = &c.px[(y * c.stride) as usize..][..c.w as usize];
                    (1..row.len()).filter(|&x| row[x] == 0 && row[x - 1] == 255).count()
                };
                check!(dots(FontFace::Regular) == 2 && dots(FontFace::Bold) == 2);
            }
        }
        // (Cozette has them all)
        for ch in ['\u{119}', '\u{142}', '\u{17c}'] {
            let own = font_face_has_glyph(FontFace::Bold, ch as u32);
            check!(own == (id == "cozette"));
            if !own {
                check!(drawn(FontFace::Regular, 44.0, &ch.to_string()).0.px == drawn(FontFace::Fixed, 44.0, &ch.to_string()).0.px);
                check!(drawn(FontFace::Bold, 44.0, &ch.to_string()).0.px == drawn(FontFace::FixedBold, 44.0, &ch.to_string()).0.px);
            }
        }
    }
    font_set_family(0);
}

/// Some letters' bold, as `Bits`: what the two families' are drawn as.
const COZETTE_BOLD: [Bits; 4] = [
    ('m', 5, &[".#####.", ".##.#.#", ".##.#.#", ".##.#.#", ".##.#.#", ".##.#.#"]),
    ('M', 7, &[".##..##", ".######", ".##.#.#", ".##.#.#", ".##..##", ".##..##", ".##..##", ".##..##"]),
    ('w', 5, &[".##..##", ".##..##", ".##.#.#", ".##.#.#", "..##.#.", "..##.#."]),
    ('&', 8, &["...##..", "..##.#.", "..##.#.", "...##..", "..#####", ".##.##.", ".##.##.", ".##.##.", "..#####"]),
];
const CREEP2_BOLD: [Bits; 3] = [
    ('K', 6, &["##.##", "####.", "###..", "##.#.", "##.#.", "##.##", "##.##"]),
    ('N', 6, &["##.##", "###.#", "###.#", "##.##", "##.##", "##.##", "##.##"]),
    ('R', 6, &["####.", "##.##", "##.##", "####.", "###..", "####.", "##.##"]),
];

// A letter's own gaps stay open in bold: one design pixel of paper between two strokes, in two rows or more, is there
// in the bold too. Printed twice as it is, Cozette's m is a black block. A gap a single row high, as in the second row
// of its M or by the leg of creep2's R, closes.
fn bold_keeps_a_letters_gaps() {
    ui_set_theme(UiTheme::Classic);
    for (id, rows, table) in [("cozette", 13, &COZETTE_BOLD[..]), ("creep2", 11, &CREEP2_BOLD[..])] {
        let fam = font_family_find(id.as_bytes()).unwrap();
        font_set_family(fam);
        for k in [2, 3, 5] {
            let px = px_of(&FONT_FAMILIES[fam], rows, k);
            for (letter, top, want) in table {
                let got = blocks_of(FontFace::Bold, px, k, *letter);
                let first = (font_ascent(FontFace::Bold, px) / k - 1 - top) as usize;
                let shown: Vec<String> = got.iter().map(|r| r[2..].iter().map(|&i| if i { '#' } else { '.' }).collect()).collect();
                let mut same = shown.iter().enumerate().all(|(y, r)| (first..first + want.len()).contains(&y) || !r.contains('#'));
                same &= want.iter().enumerate().all(|(y, w)| shown[first + y].trim_end_matches('.') == w.trim_end_matches('.'));
                if !same {
                    eprintln!("  {id}: bold {letter:?} at {k} blocks:\n    {}", shown.join("\n    "));
                }
                check!(same);
            }
        }
        // no letter or digit has three rows that are solid ink from side to side, and are not in the regular
        let px = px_of(&FONT_FAMILIES[fam], rows, 2);
        let mut letters = 0;
        for cp in (0x21..0x180).filter(|&cp| char::from_u32(cp).is_some_and(char::is_alphanumeric) && font_face_has_glyph(FontFace::Bold, cp)) {
            let ch = char::from_u32(cp).unwrap();
            let (r, b) = (blocks_of(FontFace::Regular, px, 2, ch), blocks_of(FontFace::Bold, px, 2, ch));
            let left = r.iter().filter_map(|r| r.iter().position(|&i| i)).min().unwrap();
            let right = r.iter().filter_map(|r| r.iter().rposition(|&i| i)).max().unwrap();
            // (the bold's box is a design pixel wider)
            let gone = (0..r.len()).filter(|&y| b[y][left..=right + 1].iter().all(|&i| i) && !r[y][left..=right].iter().all(|&i| i)).count();
            if gone >= 3 {
                eprintln!("  {id}: {gone} rows of the bold {ch:?} are solid");
            }
            check!(gone < 3);
            letters += 1;
        }
        check!(letters >= if id == "cozette" { 250 } else { 120 });
    }
    font_set_family(0);
    // and a pixel font of the owner's own: its H is two stems a pixel apart
    font_set_own(Some(OwnFont { regular: face(ttf(&test_font_pixel("Regular", 400)), false), bold: None }));
    let k = font_ascent(FontFace::Bold, 44.0) / (PIXEL_ROWS - PIXEL_BELOW);
    let h: Vec<String> = blocks_of(FontFace::Bold, 44.0, k, 'H').iter().map(|r| r[3..7].iter().map(|&i| if i { '#' } else { '.' }).collect()).collect();
    check!(h[2..7] == ["##.#", "##.#", "####", "##.#", "##.#"]);
    font_set_own(None);
}

// A family's number in the app kit is its own for good: an app built for another Grimoire knows it.
fn the_kits_font_numbers() {
    use grimoire::kithost::{kit_metric, M_FONT};
    let of = || kit_metric(M_FONT, (1000, 1000), 0);
    let want = [("terminess", 0), ("atkinson", 1), ("noto-sans", 2), ("literata", 3), ("cozette", 6), ("creep2", 7)];
    check!(want.len() == FONT_FAMILIES.len());
    for theme in UiTheme::ALL {
        ui_set_theme(theme);
        for (id, n) in want {
            font_set_theme_family(theme, font_family_find(id.as_bytes()));
            check!(of() == n);
        }
        font_set_own(Some(OwnFont { regular: face(ttf(&test_font_pixel("Regular", 400)), false), bold: None }));
        check!(of() == 4);
        font_set_own(None);
        // (nothing chosen: the family it starts with, or its own faces)
        let start = grimoire::store::THEME_FONTS[theme as usize].default;
        font_set_theme_family(theme, start);
        check!(of() == start.map_or(5, |f| FONT_FAMILIES[f].kit));
    }
    ui_set_theme(UiTheme::Classic);
}

// ---- a pixel font of the owner's own ----

fn pitch_of(f: &Font) -> i32 {
    facts_in_process(&ttf(f)).expect("the font passes").pitch_milli
}

// The check finds the grid of a font whose letters are on one, whatever its units, and none in any other.
fn the_check_finds_a_grid() {
    let pixel = facts_in_process(&ttf(&test_font_pixel("Regular", 400))).unwrap();
    // (an em over nine, as near as its rounded edges tell it)
    check!((pixel.pitch_milli - 111_111).abs() < 200 && (pixel.rows() - PIXEL_ROWS as f32).abs() < 0.05);
    for (file, pitch, rows) in [("Cozette-Regular.ttf", 100_000, 13.0), ("creep2-Regular.ttf", 100_000, 11.0)] {
        let f = facts_in_process(&std::fs::read(format!("{}/../assets/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
        check!(f.pitch_milli == pitch && f.rows() == rows);
    }
    // One letter with a curve, or half a pixel off: none (its half pixels are a grid the letters are not drawn in).
    check!(pitch_of(&pixel_curved()) == 0);
    check!(pitch_of(&pixel_half_off()) == 0);
    // Edges brought to a whole unit are within a unit of the grid whichever way: to the nearest, all down, all up.
    let cell = Cell { units: 1000, rows: 21, below: 5, advance: 8, tall: 2, round: f64::round };
    // (with a V of steps one design pixel high, from the foot of the line to its head: brought down, the points over
    // the baseline are nearer to it than they were and those under it farther, and the pitch that fits them all best
    // may miss one of them by more than a unit)
    for units in [256, 512, 1000, 1024, 2048] {
        for rows in 8..=40 {
            for round in [f64::round, f64::floor, f64::ceil] {
                let c = Cell { units, rows, below: rows / 4, tall: rows / 9 + 1, round, ..cell };
                let (foot, head) = (-c.below, rows - c.below);
                let mut v = vec![(0, c.at(foot)), (0, c.at(head)), (c.at(1), c.at(head))];
                for y in (foot + 1..head).rev() {
                    let x = v[v.len() - 1].0;
                    let across = c.at(head - y + 1);
                    v.extend([(x, c.at(y)), (across, c.at(y))]);
                }
                v.push((v[v.len() - 1].0, c.at(foot)));
                let f = facts_in_process(&ttf(&pixel_cell_with(c, v))).expect("the font passes");
                // (as near as edges a unit off tell it: a hundredth)
                let found = f.pitch_milli != 0 && (f.rows() - rows as f32).abs() <= rows as f32 / 100.0;
                if !found {
                    eprintln!("  {units} units of {rows} rows, a half brought to {}: {} rows", round(0.5), f.rows());
                }
                check!(found);
            }
        }
    }
    // Where a unit is a whole design pixel, a side that goes a unit across leans: no pixel font, whose other letters
    // would be sharp and that one smooth.
    let small = Cell { units: 16, rows: 16, below: 3, advance: 6, tall: 2, round: f64::round };
    check!(pitch_of(&pixel_cell(small)) == 1000);
    check!(pitch_of(&pixel_cell_with(small, vec![(1, 10), (2, 10), (3, 0), (2, 0)])) == 0);
    // The other fixtures' letters are bars of 100 and 140 units, on no pitch of theirs; a weight axis has none.
    check!(pitch_of(&test_font("Regular", 400)) == 0 && pitch_of(&test_font("Bold", 700)) == 0);
    let mut axis = test_font_pixel("Regular", 400);
    axis.wght = Some((400, 400, 700));
    check!(facts_in_process(&ttf(&axis)).unwrap().wght.is_some() && pitch_of(&axis) == 0);
    for file in ["TerminessNerdFontMono-Regular.ttf", "NotoSans-Regular.ttf", "AtkinsonHyperlegibleNext-Regular.ttf", "Literata-Regular.ttf"] {
        let f = facts_in_process(&std::fs::read(format!("{}/../assets/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
        check!(f.pitch_milli == 0);
    }
}

// Whole blocks: the nearest number, one at the least, the line within the sizes the check drew; smooth where even
// one block a design pixel is far too large.
fn the_blocks_of_a_size() {
    check!(grid_blocks(13.0, 34.0) == Some(3) && grid_blocks(13.0, 32.0) == Some(2) && grid_blocks(13.0, 64.0) == Some(5));
    check!(grid_blocks(13.0, 160.0) == Some(12) && grid_blocks(13.0, 160.5).is_none() && grid_blocks(13.0, 7.0).is_none());
    check!(grid_blocks(64.0, 160.0) == Some(2) && grid_blocks(64.0, 64.0) == Some(1));
    check!(grid_blocks(48.0, 36.0) == Some(1) && grid_blocks(48.0, 34.0).is_none());
    check!(grid_blocks(0.0, 44.0).is_none() && grid_blocks(f32::NAN, 44.0).is_none() && grid_blocks(13.0, f32::NAN).is_none());
    // the line is never outside the sizes the check draws, nor more than a third taller than asked
    for rows in 6..=64 {
        for px4 in (FONT_PX_MIN * 4.0) as i32..=(FONT_PX_MAX * 4.0) as i32 {
            let px = px4 as f32 / 4.0;
            if let Some(k) = grid_blocks(rows as f32, px) {
                let line = (k * rows) as f32;
                check!((FONT_PX_MIN..=FONT_PX_MAX).contains(&line) && line <= px * 4.0 / 3.0 + 0.01);
            }
        }
    }
}

// A pixel font of the owner's own is drawn in whole blocks, whatever its units: its text pure black and pure white,
// every advance whole blocks, its line too; the icon that is on no grid is smooth, or in Retro black and white, at the size of those blocks.
fn a_pixel_font_of_the_owners_own_is_drawn_in_blocks() {
    let text = "The quick brown fox 0123456789 {x} [y] WAVE";
    for theme in UiTheme::ALL {
        ui_set_theme(theme);
        // (how much wider a bold letter is: not at all in Retro, which draws a font that has no Bold in one weight)
        let wider = (theme != UiTheme::Retro) as i32;
        font_set_own(Some(OwnFont { regular: face(ttf(&test_font_pixel("Regular", 400)), false), bold: None }));
        for px in [12.0, 27.0, 34.0, 44.0, 64.0, 70.4, 120.0] {
            let k = (font_ascent(FontFace::Regular, px) + font_descent(FontFace::Regular, px)) / PIXEL_ROWS;
            check!(k >= 1 && font_ascent(FontFace::Regular, px) == (PIXEL_ROWS - PIXEL_BELOW) * k);
            check!(font_descent(FontFace::Regular, px) == PIXEL_BELOW * k);
            let (c, w) = drawn(FontFace::Regular, px, text);
            check!(pure(&c) && w == text.len() as i32 * PIXEL_ADVANCE * k);
            let (c, w) = drawn(FontFace::Bold, px, text);
            check!(pure(&c) && w == text.len() as i32 * (PIXEL_ADVANCE + wider) * k);
            // a letter's blocks: E, three pixels wide and five high, one pixel from the pen
            let (c, _) = drawn(FontFace::Regular, px, "E");
            for (y, row) in ["###", "#..", "###", "#..", "###"].iter().enumerate() {
                for (x, ch) in row.char_indices() {
                    for d in [0, k - 1] {
                        let at = c.px[((BASE - (5 - y as i32) * k + d) * c.stride + PEN + (1 + x as i32) * k + d) as usize];
                        check!(at == if ch == '#' { 0 } else { 255 });
                    }
                }
            }
            // the icon: smooth (in Retro black and white), as high as it is at the size of the blocks, on whole blocks of
            // advance
            let (c, w) = drawn(FontFace::Regular, px, &PIXEL_ICON.to_string());
            check!(pure(&c) == (theme == UiTheme::Retro) && w == PIXEL_ICON_ADVANCE * k);
            let ink: Vec<i32> = (0..c.h).filter(|y| c.px[(y * c.stride) as usize..][..c.w as usize].iter().any(|&v| v < 255)).collect();
            check!((ink.len() as f32 - (PIXEL_ICON_HIGH * PIXEL_ROWS * k) as f32 / UPEM as f32).abs() <= 2.0);
            // between letters it leaves them where they are
            let (c, w) = drawn(FontFace::Regular, px, &format!("E{PIXEL_ICON}E"));
            let (e, _) = drawn(FontFace::Regular, px, "E");
            check!(w == (2 * PIXEL_ADVANCE + PIXEL_ICON_ADVANCE) * k);
            let shift = ((PIXEL_ADVANCE + PIXEL_ICON_ADVANCE) * k) as usize;
            let row = |c: &Canvas, x: usize| c.px[((BASE - k) * c.stride) as usize + x];
            check!((0..(PIXEL_ADVANCE * k) as usize).all(|x| row(&c, PEN as usize + shift + x) == row(&e, PEN as usize + x)));
            // its bold is the icon printed again a design pixel on, and no more
            let (r, _) = drawn(FontFace::Regular, px, &PIXEL_ICON.to_string());
            let (b, w) = drawn(FontFace::Bold, px, &PIXEL_ICON.to_string());
            let dark = |c: &Canvas| c.px.iter().filter(|&&v| v < 128).count() as i32;
            check!(w == (PIXEL_ICON_ADVANCE + wider) * k && (dark(&b) - dark(&r)).signum() == wider);
        }
        // past the sizes the check drew it is Terminess, as every font of the owner's own
        check!(drawn(FontFace::Regular, 200.0, "E").0.px == font_with_family(0, || drawn(FontFace::Regular, 200.0, "E").0.px) || theme == UiTheme::Gothic);
        font_set_own(None);
    }
    // the same font with one curved letter is drawn as any outline font is: smooth
    ui_set_theme(UiTheme::Classic);
    font_set_own(Some(OwnFont { regular: face(ttf(&pixel_curved()), false), bold: None }));
    check!(!pure(&drawn(FontFace::Regular, 44.0, text).0));
    font_set_own(None);
}

// The check settles a pixel font's scale by the whole sizes it will be drawn at: Cozette's own file, as a font of the
// owner's own, comes out at the sizes the family was given by trying every screen (small text at 3 screen pixels a
// design pixel, the nearest to its capitals' height, is too wide), and draws what the family draws.
fn the_check_measures_the_sizes_it_will_be_drawn_at() {
    ui_set_theme(UiTheme::Classic);
    let text = "Hamburg {x} 0123 \u{f1}\u{fc}\u{df}\u{e9} \u{2014} \u{2192} \u{3b1}";
    for (file, id) in [("Cozette-Regular.ttf", "cozette"), ("creep2-Regular.ttf", "creep2")] {
        let data = std::fs::read(format!("{}/../assets/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        font_set_own(Some(OwnFont { regular: face(data, false), bold: None }));
        let family = font_family_find(id.as_bytes()).unwrap();
        for px in [34.0, 44.0, 64.0] {
            let own = drawn(FontFace::Regular, px, text);
            let built_in = font_with_family(family, || drawn(FontFace::Regular, px, text));
            check!(own.1 == built_in.1 && own.0.px == built_in.0.px);
            let bold = || drawn(FontFace::Bold, px, "Hamburg 0123 \u{fc}").0.px;
            check!(bold() == font_with_family(family, bold));
        }
        font_set_own(None);
    }
}

// A pixel font whose cell gives a text size no whole number of blocks its strings fit at: a letter of 8 x 16, 9 x 18, 11 x
// 22 or 12 x 24 is half its line wide, a tenth wider than Terminess's, and at one of the screens' sizes one block a
// design pixel is far too small and two are too wide. That size is drawn smooth, and the others in blocks, so that at
// each of them 95 of 100 strings are no wider than in Terminess, as the check says of every font; a square cell, which
// fits at none, is drawn in fewer blocks.
fn blocks_too_wide_for_the_screens_are_not_drawn() {
    ui_set_theme(UiTheme::Classic);
    let mut strings: Vec<String> = Vec::new();
    i18n_walk("es", &mut |e: &I18nEntry| {
        if e.id.is_ascii() && (3..60).contains(&e.id.len()) && !e.id.contains('\n') {
            strings.push(e.id.to_string());
        }
    });
    check!(strings.len() > 1000);
    for (advance, rows, below, blocks) in [(8, 16, 3, [0, 2, 3]), (9, 18, 4, [0, 2, 3]), (11, 22, 5, [1, 0, 2]), (12, 24, 5, [1, 0, 2])] {
        let data = ttf(&pixel_cell(Cell { units: 1000, rows, below, advance, tall: rows / 9 + 1, round: f64::round }));
        font_set_own(Some(OwnFont { regular: face(data, false), bold: None }));
        for (px, k) in [34.0, 44.0, 64.0].into_iter().zip(blocks) {
            let wide = strings.iter().filter(|s| font_measure(FontFace::Regular, px, s) > font_measure(FontFace::Fixed, px, s)).count();
            let line = font_ascent(FontFace::Regular, px) + font_descent(FontFace::Regular, px);
            if wide * 20 > strings.len() || (k != 0 && line != k * rows) {
                eprintln!("  {advance} x {rows} at {px}: a line of {line}, {wide} of {} strings too wide", strings.len());
            }
            check!(wide * 20 <= strings.len());
            check!(pure(&drawn(FontFace::Regular, px, "The quick brown fox").0) == (k != 0) && (k == 0 || line == k * rows));
            check!(line as f32 >= px * 0.6);
        }
        font_set_own(None);
    }
    let square = facts_in_process(&ttf(&pixel_cell(Cell { units: 1024, rows: 8, below: 1, advance: 8, tall: 1, round: f64::round }))).unwrap();
    check!(square.most_pm == 850 && [34.0, 44.0, 64.0].map(|px| square.grid().blocks(px * square.scale_pm as f32 / 1000.0)) == [Some(3), Some(4), Some(6)]);
    // (the families' own files fit at every size, so nothing bounds them)
    for file in ["Cozette-Regular.ttf", "creep2-Regular.ttf"] {
        check!(facts_in_process(&std::fs::read(format!("{}/../assets/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap().most_pm == 0);
    }
}

// A Bold file beside a pixel font counts only on the same grid; the bold is the regular overprinted otherwise.
fn a_bold_file_counts_on_the_same_grid() {
    ui_set_theme(UiTheme::Classic);
    let regular = || ttf(&test_font_pixel("Regular", 400));
    let facts = |f: &Font| facts_in_process(&ttf(f)).unwrap();
    let mut other = test_font_pixel("Bold", 700);
    (other.ascent, other.descent) = (pixel_units(6), pixel_units(-PIXEL_BELOW)); // (eight rows a line)
    let reg = facts(&test_font_pixel("Regular", 400));
    check!(reg.takes_bold(&facts(&test_font_pixel("Bold", 700))));
    check!(facts(&other).pitch_milli != 0 && !reg.takes_bold(&facts(&other)) && !reg.takes_bold(&facts(&test_font("Bold", 700))));
    // (a font without a grid takes any, as before)
    check!(facts(&test_font("Regular", 400)).takes_bold(&facts(&test_font_pixel("Bold", 700))));
    let set = |f: FontFace, regular: Vec<u8>, bold: Option<Vec<u8>>| {
        font_set_own(Some(OwnFont { regular: face(regular, false), bold: bold.map(|b| face(b, false)) }));
        let (c, w) = drawn(f, 44.0, "Bold 8");
        check!(pure(&c));
        font_set_own(None);
        (c.px, w)
    };
    let shot = |bold: Option<Vec<u8>>| set(FontFace::Bold, regular(), bold);
    let overprint = shot(None);
    // (the fixture's Bold is as wide as the overprint, but closes the gaps between its letters' stems, which the
    // overprint keeps)
    let bold = shot(Some(ttf(&test_font_pixel("Bold", 700))));
    check!(bold.1 == overprint.1 && bold.0 != overprint.0);
    check!(bold == set(FontFace::Regular, ttf(&test_font_pixel("Bold", 700)), None));
    check!(shot(Some(ttf(&other))) == overprint && shot(Some(ttf(&test_font("Bold", 700)))) == overprint);
}

// The sizes at 300 dpi: the whole number of screen pixels a design pixel nearest the size that makes a family's small
// letters as tall as Terminess's, for small text, body text, a sheet's title and Classic's page title.
fn the_sizes_of_the_screens() {
    ui_set_theme(UiTheme::Classic);
    for (id, rows, below, want) in [("cozette", 13, 3, [2, 3, 4, 5]), ("creep2", 11, 2, [3, 4, 5, 6])] {
        font_set_family(font_family_find(id.as_bytes()).unwrap());
        for (px, k) in [34.0, 44.0, 64.0, 70.4].into_iter().zip(want) {
            check!(font_ascent(FontFace::Regular, px) == (rows - below) * k && font_descent(FontFace::Regular, px) == below * k);
        }
    }
    font_set_family(0);
}

static CUTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

// A label a pixel font would cut short is drawn one whole step smaller when that shows it whole, on one line or
// more; not at one screen pixel a design pixel, and never a name (which "..." shortens by design) or a label in a
// face without a grid: those are cut as they were.
fn a_label_too_long_takes_the_step_under() {
    ui_set_theme(UiTheme::Classic);
    font_set_overflow_hook(Some(|_, _, _| {
        CUTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }));
    let label = "Narrow, no margin";
    let cuts = |f: &mut dyn FnMut(&mut Canvas)| {
        let was = CUTS.load(std::sync::atomic::Ordering::Relaxed);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 600, 120), 0);
        f(&mut c);
        (c, CUTS.load(std::sync::atomic::Ordering::Relaxed) - was)
    };
    let r = Rect::new(10, 10, 291, 100);
    font_set_family(font_family_find(b"creep2").unwrap());
    check!(font_measure(FontFace::Bold, 34.0, label) == 306); // (18 px a letter: three blocks, and one more in bold)
    let at_two = 22.0 / FONT_FAMILIES[font_family()].scale;
    let (left, n) = cuts(&mut |c| font_draw_left(c, FontFace::Bold, 34.0, r, label, 0));
    check!(n == 0 && left.px == cuts(&mut |c| font_draw_left(c, FontFace::Bold, at_two, r, label, 0)).0.px);
    let (mid, n) = cuts(&mut |c| font_draw_centered(c, FontFace::Bold, 34.0, r, label, 0));
    check!(n == 0 && mid.px == cuts(&mut |c| font_draw_centered(c, FontFace::Bold, at_two, r, label, 0)).0.px);
    // on two lines: "margins" is too wide for one of them until the step under
    let narrow = Rect::new(10, 10, 110, 100);
    let (_, n) = cuts(&mut |c| {
        check!(font_draw_wrapped(c, FontFace::Bold, 34.0, narrow, "No margins", 2, 0, true, 0) == 2);
    });
    check!(n == 0 && font_measure(FontFace::Bold, 34.0, "margins") > 110 && font_measure(FontFace::Bold, at_two, "margins") <= 110);
    // still too long at the step under: cut, at the size asked
    let long = "Narrow, no margin at all on this page";
    let (cut, n) = cuts(&mut |c| font_draw_left(c, FontFace::Bold, 34.0, r, long, 0));
    check!(n == 1 && cut.px == cuts(&mut |c| font_draw_left(c, FontFace::Bold, 34.0, r, "Narrow, no ma...", 0)).0.px);
    // a name is cut
    let (name, n) = cuts(&mut |c| font_draw_left_name(c, FontFace::Bold, 34.0, r, label, 0));
    check!(n == 0 && name.px == cuts(&mut |c| font_draw_left(c, FontFace::Bold, 34.0, r, "Narrow, no ma...", 0)).0.px);
    // Cozette's small text is at two already: the step under is not for reading
    font_set_family(font_family_find(b"cozette").unwrap());
    let w = font_measure(FontFace::Bold, 34.0, label);
    check!(cuts(&mut |c| font_draw_left(c, FontFace::Bold, 34.0, Rect::new(10, 10, w - 1, 100), label, 0)).1 == 1);
    // and an outline face is cut, as it always was
    for f in 0..4 {
        font_set_family(f);
        let w = font_measure(FontFace::Bold, 34.0, label);
        check!(cuts(&mut |c| font_draw_left(c, FontFace::Bold, 34.0, Rect::new(10, 10, w - 1, 100), label, 0)).1 == 1);
    }
    font_set_overflow_hook(None);
    font_set_family(0);
}

/// The rows of a canvas with ink in them: the first and the last, and the columns'.
fn ink(c: &Canvas) -> (i32, i32, i32, i32) {
    let dark = |x: i32, y: i32| c.px[(y * c.stride + x) as usize] < 128;
    let ys: Vec<i32> = (0..c.h).filter(|&y| (0..c.w).any(|x| dark(x, y))).collect();
    let xs: Vec<i32> = (0..c.w).filter(|&x| (0..c.h).any(|y| dark(x, y))).collect();
    (*ys.first().unwrap_or(&0), *ys.last().unwrap_or(&-1), *xs.first().unwrap_or(&0), *xs.last().unwrap_or(&-1))
}

// Whoever measures a label before it is drawn, or draws several at one size, asks for the size it will be drawn at
// (font_label_px): a row of buttons is all of one size, an app's name keeps to its size on two lines rather than
// taking a step that is far smaller, and its box is the name's; a paper's caption takes two lines when its bold is
// too wide for one.
fn a_label_is_measured_at_the_size_it_is_drawn_at() {
    use grimoire::appicon::AppIcon;
    use grimoire::globalui::{gui_app_label_fit, gui_app_square, gui_app_square_side};
    ui_set_theme(UiTheme::Classic);
    font_set_family(font_family_find(b"creep2").unwrap());
    let canvas = || {
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 600, 400), 0);
        c
    };
    let two = 22.0 / FONT_FAMILIES[font_family()].scale;
    // the size asked where the label fits there, on one line or two; the step under where only that holds it; the size
    // asked again where nothing does
    for (text, w, lines, want) in [("Paper", 200, 1, 34.0), ("Narrow, no margin", 291, 1, two), ("Narrow, no margin", 200, 2, 34.0), ("No margins", 110, 2, two), ("No margins", 60, 2, 34.0), ("Narrow, no margin", 100, 1, 34.0)] {
        check!(font_label_px(FontFace::Bold, 34.0, text, w, lines) == want);
        let (mut a, mut b) = (canvas(), canvas());
        font_draw_wrapped(&mut a, FontFace::Bold, 34.0, Rect::new(10, 10, w, 200), text, lines, 0, true, 0);
        font_draw_wrapped(&mut b, FontFace::Bold, want, Rect::new(10, 10, w, 200), text, lines, 0, true, 0);
        check!(a.px == b.px);
    }
    check!(font_drawn_px(FontFace::Bold, 34.0) == 33.0 / FONT_FAMILIES[font_family()].scale && font_drawn_px(FontFace::Fixed, 34.0) == 34.0);
    // buttons in a row (the staff layouts of Custom music, in Polish): the long word needs the step under, and all take it
    let r = Rect::new(20, 20, 210, 100);
    let labels = ["Wielka pi\u{119}ciolinia", "Bas 4-strunowy"];
    let px = labels.iter().map(|l| ui_button_text_px(r, l, ButtonStyle::Plain)).fold(f32::MAX, f32::min);
    check!(px == two && ui_button_text_px(r, labels[1], ButtonStyle::Plain) == 34.0);
    for l in labels {
        let (mut a, mut b) = (canvas(), canvas());
        ui_button_text_at(&mut a, r, l, ButtonStyle::Plain, px);
        ui_button_text_at(&mut b, r, "", ButtonStyle::Plain, px);
        font_draw_wrapped(&mut b, FontFace::Caps, two, Rect::new(r.x + ui_px(8.0), r.y + ui_px(8.0), r.w - 2 * ui_px(8.0), r.h - 2 * ui_px(8.0)), l, 2, 0, true, 0);
        check!(a.px == b.px);
    }
    // an app's name on the home: two lines at the small size, not one at two thirds of it
    check!(gui_app_label_fit("Package Store", 224) == (ui_small_size(), 2));
    check!(gui_app_label_fit("Files", 224) == (ui_small_size(), 1));
    // a word that only the step under holds: the name's box is what is drawn
    for name in ["Package Store", "Administrador de archivos", "Administradores"] {
        let mut c = canvas();
        let side = gui_app_square_side();
        let sq = Rect::new(300 - side / 2, 10, side, side);
        let (hit, _) = gui_app_square(&mut c, sq, 224, &AppIcon::glyph(IconKind::None), name, false);
        canvas_fill(&mut c, Rect::new(0, 0, 600, sq.y + sq.h + 1), 255);
        let (top, bottom, left, right) = ink(&c);
        check!(top > sq.y + sq.h && bottom < hit.y + hit.h && left >= hit.x && right < hit.x + hit.w);
        check!(hit.w == side || (left - hit.x <= 6 && hit.x + hit.w - right <= 12));
    }
    // a paper's caption, selected: its regular fits the tile, its bold not the tile and its gap
    let (tile, gap) = (Rect::new(150, 20, 256, 200), 30);
    let caption = "Fino, sin margen";
    let ls = ui_small_size() * 0.9;
    check!(font_measure(FontFace::Regular, ls, caption) <= tile.w && font_measure(FontFace::Bold, ls, caption) > tile.w + gap);
    for selected in [false, true] {
        let mut c = canvas();
        paper_tile_label(&mut c, tile, ui_px(10.0), gap, caption, selected);
        let (top, bottom, left, right) = ink(&c);
        // (two lines of 33 px, 40 apart, for the bold; the regular has the one it fits on)
        check!((bottom - top > 50) == selected && left >= tile.x && right < tile.x + tile.w);
    }
    font_set_family(0);
}

// The largest sizes: a pixel family makes no glyph past the caps, and its layout stays.
fn the_largest_sizes_are_capped() {
    ui_set_theme(UiTheme::Classic);
    for id in ["cozette", "creep2"] {
        font_set_family(font_family_find(id.as_bytes()).unwrap());
        for px in [2000.0, 8192.0, 150_000.0, 2_147_483.0] {
            let mut c = Canvas::default();
            assert_eq!(canvas_init(&mut c, 400, 300), 0);
            let w = font_draw(&mut c, FontFace::Bold, px, 0, 280, "Wide", 0);
            check!(w == font_measure(FontFace::Bold, px, "Wide") && w as f32 > px);
        }
    }
    font_set_family(0);
}

#[test]
fn test_pixel_fonts() {
    ui_init(300.0);
    assert_eq!(font_init(), 0, "font_init");
    run!(an_ordinary_font_draws_as_before);
    run!(a_letter_is_its_bitmap_in_blocks);
    run!(a_line_is_black_and_white);
    run!(bold_is_the_regular_overprinted_by_a_design_pixel);
    run!(bold_keeps_a_letters_gaps);
    run!(the_sizes_of_the_screens);
    run!(a_label_too_long_takes_the_step_under);
    run!(a_label_is_measured_at_the_size_it_is_drawn_at);
    run!(the_kits_font_numbers);
    run!(the_check_finds_a_grid);
    run!(the_blocks_of_a_size);
    run!(a_pixel_font_of_the_owners_own_is_drawn_in_blocks);
    run!(the_check_measures_the_sizes_it_will_be_drawn_at);
    run!(blocks_too_wide_for_the_screens_are_not_drawn);
    run!(a_bold_file_counts_on_the_same_grid);
    run!(the_largest_sizes_are_capped);
    done();
}
