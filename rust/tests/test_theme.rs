// test_theme: the themes (theme.rs, #627). Three things are held here. Every element whose drawing or measures a theme
// decides (ui.rs, globalui.rs) is drawn at three densities, against CRC-32s recorded on 65ab28c9, before the themes
// became rows of a table (Retro's, #638, which came after, stand in theme_values/retro.rs, which says how to fill it).
// A density away from 300 dpi is there for the rounding: a measure that is split or added up in another order lands on
// another pixel there. Record again (only for a change that means to look different) with
//   GRIMOIRE_GOLDEN_PRINT=1 cargo test --test test_theme -- --nocapture
// Retro is black and white, in lines of whole units, its desk on one grid. And no source but theme.rs asks which theme
// it is (nobody_else_asks_which_theme_it_is), with what no compiler can name for a theme more: the tests, the
// scenarios, the share pages' styles and the packages' document (at the end).
mod testlib;
#[path = "theme_values/retro.rs"]
mod values;
use grimoire::globalui::*;
use grimoire::prelude::*;
use grimoire::theme::ShareType;
use testlib::*;

/// The machine the values were recorded on (test_golden.rs: another one's floats round otherwise in places).
const GOLDEN_HOST: bool = cfg!(all(target_arch = "aarch64", target_os = "macos"));

const DENSITIES: [f32; 3] = [300.0, 212.0, 331.0];
const STYLES: [ButtonStyle; 4] = [ButtonStyle::Plain, ButtonStyle::Selected, ButtonStyle::Disabled, ButtonStyle::Primary];
const W: i32 = 1500;
const H: i32 = 1900;
const LONG: &str = "Sentences of a translation too long for the room it has";

fn crc32(mut crc: u32, p: &[u8]) -> u32 {
    crc = !crc;
    for &b in p {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xEDB88320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    !crc
}

/// What a scene draws on, and the numbers it was told on the way (widths, rects), which its CRC takes in too.
struct Sheet {
    c: Canvas,
    told: Vec<i32>,
}
impl Sheet {
    fn say(&mut self, v: i32) {
        self.told.push(v);
    }
    fn rect(&mut self, r: Rect) {
        self.told.extend([r.x, r.y, r.w, r.h]);
    }
}

fn frames(s: &mut Sheet) {
    for (k, radius) in [0, 6, 10, 16, 22, 40, 200].into_iter().enumerate() {
        let y = 20 + k as i32 * 220;
        ui_frame(&mut s.c, Rect::new(20, y, 400, 190), ui_px(radius as f32), 0, true, 0);
        ui_frame(&mut s.c, Rect::new(450, y, 400, 190), ui_px(radius as f32), 90, false, ui_px(5.0));
        canvas_fill(&mut s.c, Rect::new(880, y, 400, 190), 60);
        ui_frame_outside(&mut s.c, Rect::new(880, y, 400, 190), ui_px(radius as f32), 255);
    }
}

fn rules(s: &mut Sheet) {
    ui_rule(&mut s.c, 20, 1400, 40, ui_px(4.0), 0);
    ui_rule(&mut s.c, 20, 1400, 140, ui_px(3.0), 90);
    ui_ornament(&mut s.c, 20, 1400, 240, 0);
    ui_emblem(&mut s.c, 300.0, 440.0, 120.0, 0, 255);
    gui_title_rule(&mut s.c, 20, 1400, 640);
    gui_foot_rule(&mut s.c, 20, 1400, 740);
    gui_section_break(&mut s.c, 20, 1400, 840);
    gui_hair_rule(&mut s.c, 20, 1400, 940);
    s.say(gui_title_rule_h());
    s.say(gui_section_break_half());
    s.say(gui_hair_rule_h());
}

fn measures(s: &mut Sheet) {
    for v in [gui_radius(), gui_fab_radius(), ui_card_radius(), ui_slider_knob_radius(), ui_toast_max_h()] {
        s.say(v);
    }
    s.say(gui_page_title_px().to_bits() as i32);
    s.say(ui_toast_room(Rect::new(0, 0, W, H)));
    for h in [60, 88, 100, 170] {
        let h = ui_px(h as f32);
        s.say(ui_chip_w(FontFace::Bold, ui_text_size(), "Recent", h, 0, 4000));
        s.say(gui_button_row_need_w(h, "Install"));
        for st in STYLES {
            s.say(ui_button_need_w(h, IconKind::Gear, "Compartir", st));
            s.say(ui_button_need_w(h, IconKind::None, "Compartir", st));
            s.say(ui_button_two_line_w(h, "Shape by hand", st));
            s.say(ui_button_text_px(Rect::new(0, 0, 2 * h, h), "Compartir todo", st).to_bits() as i32);
        }
    }
    for titled in [true, false] {
        s.rect(ui_sheet_inner(Rect::new(30, 40, 1200, 1500), titled));
    }
}

fn buttons(s: &mut Sheet) {
    for (k, st) in STYLES.into_iter().enumerate() {
        let x = 20 + k as i32 * 360;
        let c = &mut s.c;
        ui_button(c, Rect::new(x, 20, ui_px(170.0), ui_px(170.0)), IconKind::Gear, "Tools", st);
        ui_button(c, Rect::new(x, 240, ui_px(300.0), ui_px(110.0)), IconKind::None, "Cancel", st);
        ui_button(c, Rect::new(x, 400, ui_px(300.0), ui_px(80.0)), IconKind::Plus, "", st);
        ui_button(c, Rect::new(x, 520, ui_px(80.0), ui_px(170.0)), IconKind::Plus, "On", st);
        ui_button(c, Rect::new(x, 720, ui_px(260.0), ui_px(150.0)), IconKind::None, LONG, st);
        ui_button_hollow(c, Rect::new(x, 920, ui_px(150.0), ui_px(150.0)), IconKind::Pencil, st);
        ui_button_text_at(c, Rect::new(x, 1120, ui_px(300.0), ui_px(110.0)), "Rename", st, 30.0);
        ui_card(c, Rect::new(x, 1300, 320, ui_px(118.0)), st);
        ui_row(c, Rect::new(x, 1500, 340, ui_px(118.0)), &Row { style: st, ..Row::new(IconKind::Gear, "Pair") });
    }
    ui_switch(&mut s.c, Rect::new(20, 1700, 400, ui_px(118.0)), true);
    ui_switch(&mut s.c, Rect::new(460, 1700, 400, ui_px(80.0)), false);
}

fn controls(s: &mut Sheet) {
    for (k, v) in [0.0, 0.37, 1.0].into_iter().enumerate() {
        let mut sl = Slider { min: 0.0, max: 1.0, step: 0.01, value: v, label: "Size", unit: "mm", ..Default::default() };
        ui_slider_layout(&mut sl, Rect::new(60, 20 + 140 * k as i32, 1300, ui_px(120.0)));
        ui_slider_draw(&mut s.c, &sl, None);
        gui_slider(&mut s.c, &Slider { r: Rect { y: sl.r.y + 420, ..sl.r }, track: Rect { y: sl.track.y + 420, ..sl.track }, ..sl }, Some("v"));
    }
    ui_checkbox(&mut s.c, Rect::new(60, 900, 700, ui_px(110.0)), "Every page", true);
    ui_checkbox(&mut s.c, Rect::new(60, 1060, 700, ui_px(110.0)), LONG, false);
    for (k, percent) in [0, 4, 50, 100].into_iter().enumerate() {
        gui_battery(&mut s.c, Rect::new(60 + 300 * k as i32, 1240, ui_px(56.0), ui_px(34.0)), percent);
        gui_battery(&mut s.c, Rect::new(60 + 300 * k as i32, 1340, 280, 170), percent);
    }
}

fn toasts(s: &mut Sheet) {
    let screen = Rect::new(0, 0, W, 700);
    for (k, msg) in ["Undo", "Rotation locked. Turn the lock off in Settings.", &format!("{LONG}, and then goes on, and on")].into_iter().enumerate() {
        let r = ui_toast_rect(Rect { y: screen.y + 550 * k as i32, ..screen }, msg);
        s.rect(r);
        ui_toast_at(&mut s.c, r, msg);
    }
}

fn sheets(s: &mut Sheet) {
    let a = ui_sheet(&mut s.c, Rect::new(20, 20, 1400, 800), "Stickers (12)");
    let b = ui_sheet(&mut s.c, Rect::new(200, 900, 900, 500), "");
    s.rect(a);
    s.rect(b);
}

fn kit_buttons(s: &mut Sheet) {
    for (k, st) in STYLES.into_iter().enumerate() {
        let x = 20 + k as i32 * 370;
        let c = &mut s.c;
        gui_button(c, Rect::new(x, 20, 340, ui_px(96.0)), IconKind::Download, "Install", st);
        gui_button(c, Rect::new(x, 180, 340, ui_px(96.0)), IconKind::None, "Open", st);
        gui_button(c, Rect::new(x, 340, 200, ui_px(140.0)), IconKind::Plus, "", st);
        gui_button_row(c, Rect::new(x, 520, 340, ui_px(96.0)), IconKind::Download, "Install", st);
        gui_button_row(c, Rect::new(x, 680, 340, ui_px(60.0)), IconKind::Trash, LONG, st);
        gui_icon_button(c, Rect::new(x, 820, ui_px(96.0), ui_px(96.0)), IconKind::Search, st);
        gui_icon_button(c, Rect::new(x + 180, 820, ui_px(70.0), ui_px(70.0)), IconKind::Close, st);
        gui_card(c, Rect::new(x, 1000, 340, 200), st);
    }
    for (k, on) in [false, true].into_iter().enumerate() {
        let x = 20 + k as i32 * 700;
        gui_chip(&mut s.c, Rect::new(x, 1260, 300, ui_px(88.0)), "Recent", on);
        gui_surface(&mut s.c, Rect::new(x + 330, 1260, 300, 220), on, ui_px(4.0));
    }
    let clear = gui_text_field(&mut s.c, Rect::new(20, 1520, 640, ui_px(112.0)), IconKind::Search, "ink", "Search");
    let none = gui_text_field(&mut s.c, Rect::new(720, 1520, 640, ui_px(112.0)), IconKind::Search, "", "Search");
    s.rect(clear);
    s.rect(none);
    gui_select(&mut s.c, Rect::new(20, 1700, 640, ui_px(88.0)), "Sort", "Name (A-Z)");
    gui_select(&mut s.c, Rect::new(720, 1700, 640, ui_px(112.0)), "", "Newest");
}

fn kit_tiles(s: &mut Sheet) {
    let icon = AppIcon::glyph(IconKind::Calendar);
    for (k, on) in [false, true].into_iter().enumerate() {
        let x = 60 + k as i32 * 420;
        gui_app_tile(&mut s.c, Rect::new(x, 20, 300, 340), &icon, "Calendar", on);
        let sq = Rect::new(x, 420, gui_app_square_side(), gui_app_square_side());
        let (r, lines) = gui_app_square(&mut s.c, sq, 300, &icon, "Calendar", on);
        s.rect(r);
        s.say(lines);
        let side = [ui_px(150.0), ui_px(70.0)][k];
        let shape = gui_fab(&mut s.c, Rect::new(x, 800, side, side), IconKind::Plus);
        s.say(match shape {
            GuiFabShape::None => 0,
            GuiFabShape::Cut(k) => 1000 + k,
            GuiFabShape::Round(k) => 2000 + k,
            GuiFabShape::Square => 3000,
        });
    }
    let sq = Rect::new(960, 420, gui_app_square_side(), gui_app_square_side());
    let (r, lines) = gui_app_show_all(&mut s.c, sq, 300, "Show All");
    s.rect(r);
    s.say(lines);
    gui_page_title(&mut s.c, Rect::new(20, 1100, 1400, gui_head_h()), "Library");
    s.say(gui_title_drawn().1.to_bits() as i32);
    for (k, w) in [1400, 700, 260].into_iter().enumerate() {
        gui_page_title(&mut s.c, Rect::new(20, 1260 + 200 * k as i32, w, gui_head_h()), "Handwriting for Find");
        let (whole, px) = gui_title_drawn();
        s.say(whole as i32);
        s.say(px.to_bits() as i32);
    }
}

fn kit_menus(s: &mut Sheet) {
    let screen = Rect::new(0, 0, W, H);
    let items = [
        GuiPopupItem { selected: true, ..GuiPopupItem::new(IconKind::Folder, "New folder") },
        GuiPopupItem::new(IconKind::Notebook, "New notebook"),
        GuiPopupItem { disabled: true, ..GuiPopupItem::new(IconKind::None, "Import") },
    ];
    for (title, at) in [("Sort", Rect::new(500, 700, 100, 100)), ("", Rect::new(1300, 700, 100, 100))] {
        for r in gui_popup(&mut s.c, screen, at, title, &items) {
            s.rect(r);
        }
    }
    let r = gui_tooltip(&mut s.c, screen, Rect::new(300, 960, 100, 60), "Hold for more");
    s.rect(r);
    let r = gui_tooltip(&mut s.c, screen, Rect::new(900, 20, 100, 60), "Under");
    s.rect(r);
    let inner = gui_slide_up(&mut s.c, W, H, 800, "Sort by");
    s.rect(inner);
    for (k, (on, off)) in [(false, false), (true, false), (false, true)].into_iter().enumerate() {
        let r = Rect::new(inner.x, inner.y + k as i32 * 180, inner.w, ui_px(110.0));
        gui_sheet_row(&mut s.c, r, if k == 2 { IconKind::None } else { IconKind::Sort }, "Name", on, off);
    }
}

/// The lines of the lists, what says that one of them is chosen, and the boxes that hold other boxes.
fn lists(s: &mut Sheet) {
    let c = &mut s.c;
    let h = ui_px(118.0);
    for (k, st) in STYLES.into_iter().enumerate() {
        let x = 20 + k as i32 * 360;
        ui_row_box(c, Rect::new(x, 20, 340, h), st);
        ui_row_state_box(c, Rect::new(x, 180, 340, h), ui_px(16.0), st, ui_px(3.0));
        let ink = ui_row_pick_box(c, Rect::new(x, 340, 340, h), ui_px(16.0), k % 2 == 1, ui_px(7.0), ui_px(3.0));
        ui_icon_plate(c, Rect::new(x + 20, 350, h - 20, h - 20), ui_px(12.0), ui_px(2.0));
        s.told.push(ink as i32);
        ui_row(c, Rect::new(x, 500, 340, h), &Row { style: st, ..Row::new(IconKind::Gear, LONG) }.note());
        ui_row(c, Rect::new(x, 660, 340, h), &Row { style: st, ..Row::new(IconKind::Gear, "Exit") }.button());
    }
    let rows: Vec<Rect> = (0..4).map(|i| Rect::new(20, 820 + i * (h + 16), 400, h)).collect();
    ui_row_well(c, &rows, Some(1));
    for (i, r) in rows.iter().enumerate() {
        ui_row_face(c, *r, &Row { style: if i == 1 { ButtonStyle::Selected } else { ButtonStyle::Plain }, ..Row::new(IconKind::Paper, "Pens") });
    }
    ui_row_end_box(c, Rect::new(460, 820, 400, h), ui_px(16.0), ui_px(3.0), false);
    ui_row_end_box(c, Rect::new(460, 980, 400, h), ui_px(16.0), ui_px(3.0), true);
    let picture = Rect::new(900, 820, 200, 260);
    ui_picture_frame(c, picture, 0, 0, ui_px(2.0));
    ui_picture_ticked(c, picture);
    for (k, picked) in [false, true].into_iter().enumerate() {
        let r = Rect::new(1120, 820 + 100 * k as i32, 300, 60);
        let ink = ui_caption(c, r, picked, 90);
        ui_text(c, FontFace::Regular, ui_small_size(), ui_small_size(), r, "Dot grid", 1, true, ink);
    }
    let bare = Rect::new(460, 1140, 400, 200);
    ui_panel_bare(c, bare, ui_px(24.0), ui_px(6.0));
    ui_foot_bar(c, Rect::new(900, 1180, 500, 130), ui_px(12.0), ui_px(2.0));
    ui_part_rule(c, 900, 1400, 1140, ui_px(3.0));
    let tray = Rect::new(20, 1420, 140, 460);
    let inside = ui_tray(c, tray, ui_px(22.0), ui_px(2.0), 60);
    ui_tray_break(c, inside, Rect::new(34, 1560, 112, 28), 1570, ui_px(3.0), 160);
    ui_tray_break(c, inside, Rect::new(34, 1700, 112, 14), 1706, ui_px(3.0), 160);
    let well = ui_tray_well(c, Rect::new(28, 1600, 124, 60), 6, ui_px(10.0), 0, ui_px(2.0));
    let plot = Rect::new(200, 1420, 300, 300);
    canvas_rect_outline(c, plot, ui_px(3.0), 0);
    ui_divider(c, plot.x, plot.x + plot.w, plot.y + 150, 1, 200);
    ui_plot_frame(c, plot, ui_px(3.0));
    ui_cut_over(c, Rect::new(540, 1420, 500, 80), true, |c| font_draw_left(c, FontFace::Bold, ui_text_size(), Rect::new(540, 1420, 500, 80), "Gone", ui_gray(170)));
    let asked = ui_sheet_question(c, Rect::new(540, 1540, 860, 124), "Discard it?");
    let told = [well.x, well.y, well.w, well.h, ui_tray_well_room(124, 6), asked as i32, ui_plot_marks(plot, plot.x + plot.w) as i32];
    s.told.extend(told);
    s.rect(ui_foot_box(Rect::new(0, H - 170, 100, 160), H));
    s.rect(ui_sample_room(plot));
    s.say(ui_choices_px(FontFace::Bold, ui_text_size(), ui_small_size(), &[("Area", 200), ("Whole strokes", 200)]).to_bits() as i32);
}

/// Two pictures for a seal, one of a few lines and one that fills its square to the corners.
const SEALS: [Seal; 2] = [
    [
        ".............", "......#......", ".....###.....", "....#.#.#....", "...#..#..#...", "..#...#...#..", ".###########.",
        "..#...#...#..", "...#..#..#...", "....#.#.#....", ".....###.....", "......#......", ".............",
    ],
    [
        "#############", "#...........#", "#.#########.#", "#.#.......#.#", "#.#.#####.#.#", "#.#.#...#.#.#", "#.#.#.#.#.#.#",
        "#.#.#...#.#.#", "#.#.#####.#.#", "#.#.......#.#", "#.#########.#", "#...........#", "#############",
    ],
];

/// What a page of things kept shows them with (#659): the leaders of its lists and the seals of what was earned.
fn leaders_and_seals(s: &mut Sheet) {
    for (k, (x0, x1)) in [(20, 1400), (333, 1187), (700, 742), (700, 760)].into_iter().enumerate() {
        ui_leader(&mut s.c, x0, x1, 100 + 60 * k as i32);
    }
    for (k, side) in [100, 135, 60, 25].into_iter().enumerate() {
        for (j, seal) in SEALS.iter().enumerate() {
            ui_seal(&mut s.c, Rect::new(40 + 300 * k as i32, 400 + 300 * j as i32, side + 40, side), seal);
        }
        s.say(ui_seal_side(side));
    }
}

type Scene = (&'static str, fn(&mut Sheet));
const SCENES: [Scene; 12] = [
    ("frames", frames),
    ("rules", rules),
    ("measures", measures),
    ("buttons", buttons),
    ("controls", controls),
    ("toasts", toasts),
    ("sheets", sheets),
    ("kit buttons", kit_buttons),
    ("kit tiles", kit_tiles),
    ("kit menus", kit_menus),
    ("lists", lists),
    ("leaders and seals", leaders_and_seals),
];

/// A scene drawn from nothing: the CRC-32 of its pixels and of what it was told.
fn crc_of(scene: fn(&mut Sheet)) -> u32 {
    let mut s = Sheet { c: Canvas::default(), told: Vec::new() };
    assert_eq!(canvas_init(&mut s.c, W, H), 0);
    canvas_fill(&mut s.c, Rect::new(0, 0, W, H), 255);
    scene(&mut s);
    let mut crc = 0;
    for y in 0..H {
        let at = (y * s.c.stride) as usize;
        crc = crc32(crc, &s.c.px[at..at + W as usize]);
    }
    for v in &s.told {
        crc = crc32(crc, &v.to_le_bytes());
    }
    canvas_free(&mut s.c);
    crc
}

/// Recorded on 65ab28c9 (macOS, arm64): by density, then theme, then scene; the two themes of that time. The last scene is
/// newer than they are (#659). Retro's are in theme_values/retro.rs.
const K_CRC: [[[u32; SCENES.len()]; 2]; DENSITIES.len()] = [
    [
        // 300 dpi: Gothic, Classic
        [
            0x22ad495a, 0xfdb76152, 0x91d53196, 0xa459c349, 0x0615f029,
            0xc4b25464, 0x5f05458d, 0x26ca6ba8, 0x3c4e9d21, 0x1bf4b30c,
            0x1bea2878, 0x4abd8496,
        ],
        [
            0xcbeb648e, 0x521d87b3, 0xd51c4c52, 0x38b964ce, 0x60b4f779,
            0x2d54a245, 0xe1ba8f52, 0x242cfe92, 0x4fee9bc5, 0xea0c60de,
            0xbdf8a699, 0x4abd8496,
        ],
    ],
    [
        // 212 dpi: Gothic, Classic
        [
            0x784be161, 0x610dafbe, 0xe84d812d, 0x6485f941, 0x5fafdc92,
            0xb813ce8e, 0x6fc7278b, 0x52f61bae, 0x6e1a4b38, 0xa789f15a,
            0x0de72bbf, 0x77f33b15,
        ],
        [
            0x8f20ae73, 0xfd04835d, 0xe1c50d21, 0xfd3752d7, 0x36150ec5,
            0x6eff722b, 0x2286ec96, 0xf6b0fece, 0x2f1dad22, 0x7ffd05d0,
            0x3a2e290a, 0x77f33b15,
        ],
    ],
    [
        // 331 dpi: Gothic, Classic
        [
            0x75c88046, 0xff5c1e9f, 0x0150b131, 0x4784403e, 0x5fd2a920,
            0x67599723, 0x6ea28dcd, 0x79770cdf, 0x556ef28d, 0x29746e2c,
            0xa3697316, 0x4abd8496,
        ],
        [
            0x47b43914, 0x0c42c490, 0x4587e5b9, 0x70b5327e, 0x7c1de4b9,
            0xcff20e4b, 0x13ff7c0a, 0x12fe70d5, 0x5d805787, 0xf2cb4662,
            0x03dd65ca, 0x4abd8496,
        ],
    ],
];

fn every_element_draws_what_it_drew() {
    let print = std::env::var_os("GRIMOIRE_GOLDEN_PRINT").is_some();
    let mut retro = [[0; DENSITIES.len()]; SCENES.len()];
    for (d, dpi) in DENSITIES.into_iter().enumerate() {
        ui_init(dpi);
        for (t, theme) in UiTheme::ALL.into_iter().enumerate() {
            let name = theme.spec().id;
            ui_set_theme(theme);
            let got = SCENES.map(|(_, scene)| crc_of(scene));
            let Some(recorded) = K_CRC[d].get(t) else {
                assert_eq!(theme, UiTheme::Retro, "a theme more has values of its own: a file beside theme_values/retro.rs");
                for (k, v) in got.into_iter().enumerate() {
                    retro[k][d] = v;
                }
                continue;
            };
            if print {
                println!("    // {dpi} dpi, {name}\n    {got:#010x?}");
                continue;
            }
            for (k, (scene, _)) in SCENES.iter().enumerate() {
                if GOLDEN_HOST && got[k] != recorded[k] {
                    eprintln!("  {scene}, {name}, {dpi} dpi: {:#010x}, recorded {:#010x}", got[k], recorded[k]);
                    check!(false);
                }
            }
        }
    }
    ui_init(300.0);
    ui_set_theme(UiTheme::Gothic);
    if GOLDEN_HOST {
        for (k, (scene, _)) in SCENES.iter().enumerate() {
            values::retro_holds(scene, retro[k]);
        }
    }
}

#[test]
fn test_theme() {
    i18n_apply("en");
    assert_eq!(font_init(), 0);
    run!(every_element_draws_what_it_drew);
    done();
}

// ---- black and white, in whole units (#638) ----

/// `draw` on white in Retro at `dpi`, the canvas W by H.
fn in_retro(dpi: f32, draw: impl FnOnce(&mut Sheet)) -> Canvas {
    let mut s = Sheet { c: Canvas::default(), told: Vec::new() };
    assert_eq!(font_init(), 0);
    ui_init(dpi);
    ui_set_theme(UiTheme::Retro);
    assert_eq!(canvas_init(&mut s.c, W, H), 0);
    canvas_fill(&mut s.c, Rect::new(0, 0, W, H), 255);
    draw(&mut s);
    ui_init(300.0);
    ui_set_theme(UiTheme::Gothic);
    s.c
}

/// The pixels of c that are neither black nor white, by what they are.
fn grays(c: &Canvas) -> Vec<(i32, i32, u8)> {
    let at = |x: i32, y: i32| c.px[(y * c.stride + x) as usize];
    (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).map(|(x, y)| (x, y, at(x, y))).filter(|p| !matches!(p.2, 0 | 255)).collect()
}

/// What in the scenes is not of Retro's drawing: the gray the frames' third column stands on, a picture's, and the
/// ornament and the emblem, which no element draws in a theme that does not ask for them.
const NOT_RETROS: [(&str, Rect); 2] = [("frames", Rect { x: 880, y: 20, w: 400, h: 1510 }), ("rules", Rect { x: 20, y: 200, w: 1380, h: 370 })];

// Every element, with its text, in every state the scenes have: no pixel of it is gray.
#[test]
fn retro_is_black_and_white() {
    for dpi in DENSITIES {
        for (name, scene) in SCENES {
            let c = in_retro(dpi, scene);
            let other = |x: i32, y: i32| NOT_RETROS.iter().any(|(scene, r)| *scene == name && (r.x..r.x + r.w).contains(&x) && (r.y..r.y + r.h).contains(&y));
            let found: Vec<_> = grays(&c).into_iter().filter(|&(x, y, _)| !other(x, y)).collect();
            assert!(found.is_empty(), "{name}, {dpi} dpi: {} gray pixels, {:?}", found.len(), &found[..found.len().min(12)]);
        }
    }
}

// A label of a script the face has not: its glyphs come from the smooth face it borrows them from, and have no gray edge
// either, while another theme with the same pixel face keeps them.
#[test]
fn a_borrowed_glyph_is_black_and_white_in_retro() {
    let label = |s: &mut Sheet| {
        ui_button(&mut s.c, Rect::new(20, 20, 700, 110), IconKind::None, "\u{8a2d}\u{5b9a}\u{3092}\u{958b}\u{304f}", ButtonStyle::Plain);
        ui_text(&mut s.c, FontFace::Regular, ui_small_size(), ui_small_size(), Rect::new(20, 200, 900, 60), "\u{65e5}\u{672c}\u{8a9e} \u{16a0}", 1, false, 0);
    };
    for dpi in DENSITIES {
        let c = in_retro(dpi, label);
        assert_eq!(grays(&c), [], "{dpi} dpi");
        assert!(c.px.iter().filter(|&&p| p == 0).count() > 3000, "{dpi} dpi: nothing was drawn");
    }
}

// A leader and a seal are one drawing in every theme (#659): a stamp pressed on a page is no part of its look. The dots
// of two lines stand under each other wherever each starts, and a leader too short to lead is none.
#[test]
fn a_leader_and_a_seal_are_the_same_in_every_theme() {
    let drawn = |theme: UiTheme, draw: &dyn Fn(&mut Canvas)| {
        ui_set_theme(theme);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 400, 240), 0);
        canvas_fill(&mut c, Rect::new(0, 0, 400, 240), 255);
        draw(&mut c);
        c
    };
    assert_eq!(font_init(), 0);
    ui_init(300.0);
    for t in UiTheme::ALL {
        for (k, seal) in SEALS.iter().enumerate() {
            let of = |t| drawn(t, &|c| ui_seal(c, Rect::new(20, 20, 120, 120), seal));
            let c = of(t);
            assert!(c.px == of(UiTheme::Gothic).px && grays(&c).is_empty(), "{t:?}, seal {k}");
            // four pixels a cell, a unit, in a seal of 100 px; a line of two cells, white inside it, and nothing at its corner
            let black = |x: i32, y: i32| c.px[((30 + y) * c.stride + 30 + x) as usize] == 0;
            assert!((0..100).all(|y| (0..100).all(|x| black(x, y) == black(x / 4 * 4, y / 4 * 4))), "{t:?}, seal {k}");
            assert!(black(50, 0) && black(50, 4) && !black(50, 8) && black(0, 50) && !black(0, 0), "{t:?}, seal {k}: its line");
        }
        let c = drawn(t, &|c| {
            ui_leader(c, 20, 380, 60);
            ui_leader(c, 73, 341, 120);
            ui_leader(c, 100, 133, 180);
        });
        let dots = |y: i32| (0..400).filter(|&x| c.px[((y - 1) * c.stride + x) as usize] == 0).collect::<Vec<_>>();
        let (long, short) = (dots(60), dots(120));
        assert!(long.len() > short.len() && short.iter().all(|x| long.contains(x)), "{t:?}: the dots of two lines");
        assert!(long[0] >= 20 && long[long.len() - 1] < 380 && short[0] >= 73 && short[short.len() - 1] < 341, "{t:?}");
        assert!(dots(180).is_empty(), "{t:?}: a leader that leads nowhere");
    }
    ui_set_theme(UiTheme::Gothic);
}

/// A sheet's content is where it is in Gothic: the heavy edge and the shade take their room out of the inset.
#[test]
fn a_sheets_content_does_not_move_in_retro() {
    for dpi in DENSITIES {
        for card in [Rect::new(30, 40, 1200, 1500), Rect::new(0, 78, 1404, 1700), Rect::new(211, 300, 640, 333)] {
            for titled in [true, false] {
                ui_init(dpi);
                ui_set_theme(UiTheme::Gothic);
                let gothic = ui_sheet_inner(card, titled);
                ui_set_theme(UiTheme::Retro);
                assert_eq!(ui_sheet_inner(card, titled), gothic, "{card:?}, titled {titled}, {dpi} dpi");
                let face = ui_sheet_room(card);
                assert!(rect_contains_rect(rect_inflate(face, -4 * ui_unit()), gothic), "{card:?}: on the sheet's edge, {dpi} dpi");
            }
        }
    }
    ui_init(300.0);
    ui_set_theme(UiTheme::Gothic);
}

/// What a package draws as disabled leaves what stands beside it as it is: a text with no width of its own has a rect
/// that runs to the body's edge.
#[test]
fn a_packages_disabled_text_cuts_only_itself() {
    use grimoire::kithost::{kit_render, KitCmd};
    const DISABLED: i32 = 2 << 4;
    let body = Rect::new(0, 0, W, H);
    let button = Rect::new(820, 40, 340, 110);
    assert_eq!(font_init(), 0);
    for theme in UiTheme::ALL {
        ui_init(300.0);
        ui_set_theme(theme);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, W, H), 0);
        canvas_fill(&mut c, body, 255);
        let mut texts = Vec::new();
        kit_render(&mut c, body, body, KitCmd::Button(button, "Ready".into(), String::new(), 0), &mut texts);
        canvas_fill(&mut c, Rect::new(20, 300, 700, 100), 0);
        let before = c.px.clone();
        for (y, cmd) in [
            (40, KitCmd::Text(Rect::new(20, 40, W - 20, 110), "Not now".into(), 0, DISABLED)),
            (300, KitCmd::Lines(Rect::new(740, 300, W - 740, 100), vec!["Not now".into()], 0, DISABLED, false)),
        ] {
            kit_render(&mut c, body, body, cmd, &mut texts);
            let same = |r: Rect| (r.y..r.y + r.h).all(|y| (r.x..r.x + r.w).all(|x| c.px[(y * c.stride + x) as usize] == before[(y * c.stride + x) as usize]));
            assert!(same(button) && same(Rect::new(20, 300, 700, 100)), "{theme:?}: the text at {y} changed what stands beside it");
        }
        assert!(c.px != before, "{theme:?}: no text was drawn");
    }
    ui_set_theme(UiTheme::Gothic);
}

type Shape = (&'static str, fn(&mut Canvas, Rect));
/// How many of the first of SHAPES may be as small as an icon.
const SMALL: usize = 17;
/// Every element that has a line, an edge, a dot or a pattern, with no text and no icon in it, drawn in a rect.
const SHAPES: [Shape; 58] = [
    ("a box", |c, r| ui_box(c, r, 16, 0, 3)),
    ("a primary box", |c, r| ui_box(c, r, 16, 0, 6)),
    ("a picked box", |c, r| ui_box(c, r, 16, 0, 9)),
    ("a disabled box", |c, r| ui_box(c, r, 16, 170, 3)),
    ("a panel", |c, r| ui_panel(c, r, 16, 4)),
    ("a well", |c, r| ui_well(c, r, 16, 140, 3)),
    ("a ticked box", |c, r| ui_tick_box(c, r, 6, true, 3)),
    ("a box not ticked", |c, r| ui_tick_box(c, r, 6, false, 3)),
    ("a picture's frame", |c, r| ui_picture_frame(c, r, 16, 0, 4)),
    ("a picked picture's frame", |c, r| ui_picture_frame(c, r, 16, 0, 9)),
    ("the focus", |c, r| ui_focus_frame(c, r, 16, 6)),
    ("a disc", |c, r| ui_disc(c, middle(r).0, middle(r).1, r.h as f32 / 2.0, 0)),
    ("a ring", |c, r| ui_ring(c, middle(r).0, middle(r).1, r.h as f32 / 2.0, 3.0)),
    ("a graph's dot, of one link", |c, r| ui_graph_dot(c, middle(r).0, middle(r).1, r.h as f32 / 2.0, 3.0, 1)),
    ("a graph's dot, of two", |c, r| ui_graph_dot(c, middle(r).0, middle(r).1, r.h as f32 / 2.0, 3.0, 2)),
    ("a graph's dot, of many", |c, r| ui_graph_dot(c, middle(r).0, middle(r).1, r.h as f32 / 2.0, 3.0, 4)),
    ("a lozenge", |c, r| ui_lozenge(c, middle(r).0, middle(r).1, r.h as f32 / 2.0, 0)),
    ("a line", |c, r| ui_hline(c, r.x, r.x + r.w, r.y, 3, 120)),
    ("a line down", |c, r| ui_vline(c, r.x, r.y, r.y + r.h, 2, 0)),
    ("a divider", |c, r| ui_divider(c, r.x, r.x + r.w, r.y, 2, 190)),
    ("a divider down", |c, r| ui_divider_v(c, r.x, r.y, r.y + r.h, 2, 190)),
    ("a heading's band", |c, r| ui_heading_band(c, r, 225)),
    ("a grip", |c, r| ui_grip(c, r)),
    ("a dot", |c, r| ui_dot(c, r.x as f32 + 30.0, r.y as f32 + 30.0, 9.0, 0)),
    ("a scroll's track", |c, r| ui_scroll_track(c, r, 200)),
    ("a box in dashes", |c, r| ui_dash_rect(c, r, 3, 12, 9, 2)),
    ("a rule", |c, r| ui_rule(c, r.x, r.x + r.w, r.y, 3, 0)),
    ("a title's rule", |c, r| gui_title_rule(c, r.x, r.x + r.w, r.y)),
    ("a foot's rule", |c, r| gui_foot_rule(c, r.x, r.x + r.w, r.y + 30)),
    ("a section's break", |c, r| gui_section_break(c, r.x, r.x + r.w, r.y + 40)),
    ("a hair rule", |c, r| gui_hair_rule(c, r.x, r.x + r.w, r.y)),
    ("a button", |c, r| ui_button(c, r, IconKind::None, "", ButtonStyle::Plain)),
    ("a primary button", |c, r| ui_button(c, r, IconKind::None, "", ButtonStyle::Primary)),
    ("a disabled button", |c, r| ui_button(c, r, IconKind::None, "", ButtonStyle::Disabled)),
    ("a card", |c, r| ui_card(c, r, ButtonStyle::Plain)),
    ("a switch that is on", |c, r| ui_switch(c, r, true)),
    ("a switch that is off", |c, r| ui_switch(c, r, false)),
    ("a sheet", |c, r| _ = ui_sheet(c, r, "")),
    ("a kit's button", |c, r| gui_button(c, r, IconKind::None, "", ButtonStyle::Plain)),
    ("a round button", |c, r| gui_icon_button(c, r, IconKind::None, ButtonStyle::Plain)),
    ("a chip", |c, r| gui_chip(c, r, "", false)),
    ("a field", |c, r| _ = gui_text_field(c, r, IconKind::None, "", "")),
    ("a select", |c, r| gui_select(c, r, "", "")),
    ("the + button", |c, r| _ = gui_fab(c, r, IconKind::None)),
    ("a battery", |c, r| gui_battery(c, r, 100)),
    ("a curve", |c, r| ui_poly(c, &[(r.x as f32, r.y as f32), (r.x as f32 + 61.0, r.y as f32 + 90.0), (r.x as f32 + 117.0, r.y as f32 + 4.0)], 6.0, 0)),
    ("a curve in dashes", |c, r| ui_dash_poly(c, &[(r.x as f32, r.y as f32), (r.x as f32 + 61.0, r.y as f32 + 90.0)], 5, 20, 14, 3)),
    ("a sheet from the top", |c, r| ui_drawer(c, r, 2)),
    ("a tray with a control on it", |c, r| {
        let inside = ui_tray(c, r, 16, 2, 20);
        let control = Rect::new(r.x + 14, r.y + 40, 60, 60);
        ui_box(c, control, 16, 0, 3);
        ui_seat(c, inside, control, 8);
    }),
    ("text on the desk", |c, r| gui_ground_text(c, r, FontFace::Bold, 44.0, "")),
    ("a list's line", |c, r| ui_row_box(c, r, ButtonStyle::Plain)),
    ("a panel with controls to its edges", |c, r| ui_panel_bare(c, r, 24, 6)),
    ("a foot's bar", |c, r| ui_foot_bar(c, r, 12, 2)),
    ("a categories' well", |c, r| ui_row_well(c, &[Rect { h: r.h / 2 - 8, ..r }, Rect { y: r.y + r.h / 2, h: r.h / 2, ..r }], Some(0))),
    ("the groups of a tray", |c, r| ui_tray_break(c, r, Rect { h: 28, ..r }, r.y + 4, 3, 160)),
    ("a tray's well", |c, r| _ = ui_tray_well(c, r, 6, 10, 0, 2)),
    ("the line of a screen's controls", |c, r| ui_part_rule(c, r.x, r.x + r.w, r.y + 20, 3)),
    ("a leader", |c, r| ui_leader(c, r.x, r.x + r.w, r.y + 40)),
];
/// The middle of r.
fn middle(r: Rect) -> (f32, f32) {
    (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0)
}

// A line, an edge or a dot is as thick as a whole number of units, at every density and wherever it stands: over what a
// shape draws, no run of black pixels is thinner than that, or a unit and a part. (A box's own width is any number: a
// run of more than a few units is its length.)
#[test]
fn retros_lines_are_whole_units() {
    for (dpi, u) in DENSITIES.into_iter().zip([4, 3, 4]) {
        for (k, (name, draw)) in SHAPES.into_iter().enumerate() {
            for r in [Rect::new(41, 59, 403, 131), Rect::new(38, 57, 122, 121), Rect::new(33, 34, 37, 38)] {
                if r.w < 100 && k >= SMALL {
                    continue;
                }
                let c = in_retro(dpi, |s| draw(&mut s.c, r));
                assert_eq!(grays(&c), [], "{name}, {dpi} dpi");
                let black = |x: i32, y: i32| (0..c.w).contains(&x) && (0..c.h).contains(&y) && c.px[(y * c.stride + x) as usize] == 0;
                let run = |x: i32, y: i32, dx: i32, dy: i32| {
                    let far = |s: i32| (1..).take_while(|k| black(x + s * k * dx, y + s * k * dy)).count() as i32;
                    1 + far(1) + far(-1)
                };
                let mut ink = 0;
                for y in 0..260 {
                    for x in 0..520 {
                        if black(x, y) {
                            let thick = run(x, y, 1, 0).min(run(x, y, 0, 1));
                            assert!(thick % u == 0 || thick > 4 * u, "{name} in {r:?}, {dpi} dpi: {thick} px of black at {x}, {y}");
                            ink += 1;
                        }
                    }
                }
                assert!(ink > 0, "{name} in {r:?}, {dpi} dpi: nothing drawn");
            }
        }
    }
}

// The desk is on a grid fixed to the screen, so that a part drawn again joins what stands round it: one dot of a unit
// in every eight square units.
#[test]
fn the_desk_is_the_same_whatever_part_of_it_is_drawn() {
    for (dpi, u) in DENSITIES.into_iter().zip([4, 3, 4]) {
        let whole = in_retro(dpi, |s| ui_ground(&mut s.c, Rect::new(0, 0, W, H)));
        let parts = in_retro(dpi, |s| {
            for y in (0..H).step_by(97) {
                for x in (0..W).step_by(131) {
                    ui_ground(&mut s.c, Rect::new(x, y, 131, 97));
                }
            }
        });
        assert!(whole.px == parts.px, "{dpi} dpi");
        let square = 24 * u;
        let dark = (0..square).flat_map(|y| (0..square).map(move |x| (x, y))).filter(|&(x, y)| whole.px[(y * whole.stride + x) as usize] == 0).count() as i32;
        assert_eq!(dark * 8, square * square, "{dpi} dpi");
        assert_eq!(grays(&whole), []);
    }
    // A part of a screen's ground, the panel its page is on over the desk, is what the whole has there; no edge of the panel
    // cuts a dot of the desk, and nothing of the page is on the desk where a screen's margin is.
    for (dpi, u) in DENSITIES.into_iter().zip([4, 3, 4]) {
        for (what, panel) in [
            ("a header's", gui_page_panel as fn(i32, i32) -> Rect),
            ("Files'", |w, h| gui_page_panel_over(w, h - 170)),
            ("the Graph's", |w, h| gui_page_panel_wide(w, h, true)),
            ("a picker's", |w, h| gui_page_panel_wide(w, h, false)),
        ] {
            let mut on = RECT_EMPTY;
            let whole = in_retro(dpi, |s| {
                on = panel(W, H);
                gui_ground_on(&mut s.c, on, Rect::new(0, 0, W, H));
            });
            let parts = in_retro(dpi, |s| {
                for y in (0..H).step_by(97) {
                    for x in (0..W).step_by(131) {
                        gui_ground_on(&mut s.c, on, Rect::new(x, y, 131, 97));
                    }
                }
            });
            assert!(whole.px == parts.px, "{what}, {dpi} dpi");
            let at = |x: i32, y: i32| whole.px[(y * whole.stride + x) as usize];
            for y in (0..=H - u).step_by(u as usize) {
                for x in (0..=W - u).step_by(u as usize) {
                    let same = (0..u * u).all(|k| at(x + k % u, y + k / u) == at(x, y));
                    assert!(same || rect_contains_rect(on, Rect::new(x, y, u, u)), "{what}, {dpi} dpi: a dot cut at {x}, {y}");
                }
            }
        }
    }
    // (plain paper in the others)
    for theme in UiTheme::ALL.into_iter().filter(|&t| t != UiTheme::Retro) {
        ui_set_theme(theme);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 300, 300), 0);
        ui_ground(&mut c, Rect::new(0, 0, 300, 300));
        assert!(c.px.iter().all(|&p| p == 255), "{theme:?}");
    }
    ui_set_theme(UiTheme::Gothic);
}

// ---- nobody else asks which theme it is ----

/// What may still name a theme: the file under src, the word, and why. A word is an identifier with a theme's id in it
/// (gothic, classic, retro), or a string that is one of them. A line here that no source needs any more fails the test too.
const NAMES_A_THEME: [(&str, &str, &str); 12] = [
    ("font.rs", "Classic", "the fonts before a theme is set, and font_set_family and font_family: Classic's own choice since 2.1"),
    ("store.rs", "Classic", "settings.ini: where the lines of Classic's font stand among the others (2.1)"),
    ("store.rs", "classic", "the same line's local"),
    ("settingsmenu.rs", "STYLE_GOTHIC", "the Style row's words for it, which its row in theme.rs names"),
    ("settingsmenu.rs", "STYLE_CLASSIC", "the same"),
    ("settingsmenu.rs", "STYLE_RETRO", "the same"),
    ("bin/mkicon.rs", "Gothic", "the Library cover is drawn in Gothic, by hand, once"),
    ("bin/mklogo.rs", "Gothic", "the logo is drawn in Gothic's title face, by hand, once"),
    ("assets.rs", "FONT_DOTGOTHIC16", "the name of a font"),
    ("font.rs", "FONT_DOTGOTHIC16", "the name of a font"),
    ("btapi.rs", "classic", "Bluetooth Classic"),
    ("library.rs", "classic", "Bluetooth Classic"),
];

/// What may still tell a theme's number apart: the file, what the reader below calls it, and why.
const TELLS_THEMES_APART: [(&str, &str, &str); 1] = [("font.rs", "theme compared", "whether the owner's font in memory is the one of the theme in use")];

/// What is kept by theme outside theme.rs: the fonts' tables, and what the owner chose for each theme.
const KEPT_BY_THEME: [&str; 4] = ["THEME_FACES", "THEME_FONTS", "fonts", "family"];

/// A source as its words and signs: comments left out, a string as `"` and what it holds, `==`, `!=`, `::` and `=>`
/// each one sign.
fn tokens(src: &str) -> Vec<(usize, String)> {
    let b = src.as_bytes();
    let at = |i: usize| b.get(i).copied().unwrap_or(0);
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80;
    let (mut out, mut i, mut line) = (Vec::new(), 0, 1);
    while i < b.len() {
        let (from, from_line) = (i, line);
        let c = b[i];
        // a raw string: r"...", r#"..."#, br#"..."#
        let raw = {
            let mut j = i + (at(i) == b'b') as usize;
            if at(j) == b'r' && (i == 0 || !word(at(i - 1))) {
                j += 1;
                let hashes = (j..).take_while(|&k| at(k) == b'#').count();
                (at(j + hashes) == b'"').then_some((j + hashes + 1, hashes))
            } else {
                None
            }
        };
        if let Some((start, hashes)) = raw {
            let close = format!("\"{}", "#".repeat(hashes));
            let end = src[start..].find(&close).map_or(b.len(), |n| start + n);
            out.push((from_line, format!("\"{}", &src[start..end])));
            i = (end + close.len()).min(b.len());
        } else if c == b'/' && at(i + 1) == b'/' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c == b'/' && at(i + 1) == b'*' {
            let mut deep = 0;
            loop {
                if at(i) == b'/' && at(i + 1) == b'*' {
                    (deep, i) = (deep + 1, i + 2);
                } else if at(i) == b'*' && at(i + 1) == b'/' {
                    (deep, i) = (deep - 1, i + 2);
                } else {
                    i += 1;
                }
                if deep == 0 || i >= b.len() {
                    break;
                }
            }
        } else if c == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += 1 + (b[i] == b'\\') as usize;
            }
            i = (i + 1).min(b.len());
            out.push((from_line, format!("\"{}", String::from_utf8_lossy(&b[from + 1..i.max(from + 2) - 1]))));
        } else if c == b'\'' {
            // a character, or a lifetime
            let end = if at(i + 1) == b'\\' { src[i + 3..].find('\'').map(|n| i + 3 + n) } else { src[i + 1..].char_indices().nth(1).filter(|(_, c)| *c == '\'').map(|(n, _)| i + 1 + n) };
            i = end.map_or(i, |e| e) + 1;
        } else if word(c) {
            while i < b.len() && word(b[i]) {
                i += 1;
            }
            out.push((from_line, src[from..i].to_string()));
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else {
            let two = matches!((c, at(i + 1)), (b'=', b'=') | (b'!', b'=') | (b':', b':') | (b'=', b'>'));
            i += 1 + two as usize;
            out.push((from_line, src[from..i].to_string()));
        }
        line += b[from..i].iter().filter(|&&c| c == b'\n').count();
    }
    out
}

/// The tokens without what only a test build has: each item, statement or field after a `#[cfg(test)]`.
fn without_tests(t: Vec<(usize, String)>) -> Vec<(usize, String)> {
    let is = |i: usize, s: &str| t.get(i).is_some_and(|x| x.1 == s);
    // (past the bracket that closes the one at i)
    let past = |mut i: usize| {
        let mut deep = 0;
        while let Some((_, s)) = t.get(i) {
            deep += matches!(s.as_str(), "(" | "[" | "{") as i32 - matches!(s.as_str(), ")" | "]" | "}") as i32;
            i += 1;
            if deep == 0 {
                break;
            }
        }
        i
    };
    let (mut out, mut i) = (Vec::new(), 0);
    while i < t.len() {
        let tests = is(i, "#") && is(i + 1, "[") && is(i + 2, "cfg") && is(i + 3, "(") && (is(i + 4, "test") || is(i + 4, "all") && is(i + 6, "test"));
        if !tests {
            out.push(t[i].clone());
            i += 1;
            continue;
        }
        while is(i, "#") {
            i = past(i + 1);
        }
        const ITEMS: [&str; 13] = ["fn", "mod", "impl", "struct", "enum", "static", "const", "use", "trait", "thread_local", "type", "unsafe", "let"];
        let mut head = i;
        if is(head, "pub") {
            head = if is(head + 1, "(") { past(head + 1) } else { head + 1 };
        }
        let item = t.get(head).is_some_and(|x| ITEMS.contains(&x.1.as_str()));
        let open = is(head, "use") || is(head, "let") || is(head, "static") || is(head, "const") && !is(head + 1, "fn");
        while let Some((_, s)) = t.get(i) {
            match s.as_str() {
                ";" => {
                    i += 1;
                    break;
                }
                "," if !item => {
                    i += 1;
                    break;
                }
                "{" if !open => {
                    i = past(i);
                    break;
                }
                "(" | "[" | "{" => i = past(i),
                "}" | ")" | "]" => break, // (the last field or statement of its block)
                _ => i += 1,
            }
        }
    }
    out
}

/// The theme a source names at `i` (`UiTheme::Gothic`; COUNT, ALL and the functions are no theme).
fn named(t: &[(usize, String)], i: usize) -> Option<&str> {
    let s = |i: usize| t.get(i).map_or("", |x| x.1.as_str());
    let mut name = s(i + 2).chars();
    let theme = name.next().is_some_and(char::is_uppercase) && name.next().is_some_and(char::is_lowercase);
    (s(i) == "UiTheme" && s(i + 1) == "::" && theme).then(|| s(i + 2))
}

/// Where a source tells the themes apart by what is not a name alone: a theme, or a row's names, compared; a `match` on a
/// theme; a table of its own by theme; a theme by its number.
fn tells_apart(t: &[(usize, String)]) -> Vec<(usize, String)> {
    let s = |i: usize| t.get(i).map_or("", |x| x.1.as_str());
    let theme = |i: usize| {
        let w = s(i);
        w == "theme" || w.ends_with("_theme") && !w.starts_with("set_") && !w.contains("_set_") || matches!(w, "kit_number" | "style_row")
    };
    let mut out = Vec::new();
    for i in 0..t.len() {
        if s(i) == "from_index" && s(i.wrapping_sub(2)) == "UiTheme" && s(i + 2).starts_with(|c: char| c.is_ascii_digit()) {
            out.push((t[i].0, format!("UiTheme::from_index({})", s(i + 2))));
        }
        // a theme's own value, as it is or as its number
        if let Some(name) = named(t, i) {
            let end = i + if s(i + 3) == "as" { 5 } else { 3 };
            if matches!(s(end), "==" | "!=") || i > 0 && matches!(s(i - 1), "==" | "!=") {
                out.push((t[i].0, format!("UiTheme::{name} compared")));
            }
        }
        if !theme(i) {
            continue;
        }
        // the end of the value: past its (), and an `as` and its type
        let mut end = i + 1;
        if s(end) == "(" && s(end + 1) == ")" {
            end += 2;
        }
        let number = s(end) == "as";
        if number {
            end += 2;
        }
        // its start: the words before it in the same path
        let mut from = i;
        while from >= 2 && matches!(s(from - 1), "." | "::") {
            from -= 2;
        }
        let before = if from > 0 { s(from - 1) } else { "" };
        // (`x.theme = theme` and a call's `theme,` are no question)
        if matches!(s(end), "==" | "!=") || matches!(before, "==" | "!=") {
            out.push((t[i].0, format!("{} compared", s(i))));
        }
        if before == "match" || before == "(" && from >= 3 && s(from - 3) == "matches" {
            out.push((t[i].0, format!("a match on {}", s(i))));
        }
        if number && s(end) == "]" {
            // (from the `[` this ends)
            let (mut k, mut deep) = (end, 0);
            loop {
                deep += (s(k) == "]") as i32 - (s(k) == "[") as i32;
                if deep == 0 || k == 0 {
                    break;
                }
                k -= 1;
            }
            let table = s(k.wrapping_sub(1));
            if !KEPT_BY_THEME.contains(&table) {
                out.push((t[i].0, format!("{table} by {}", s(i))));
            }
        }
    }
    out
}

fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

// Outside theme.rs nothing asks which theme it is to decide how a thing looks: a place that draws reads the field of
// the theme's row that decides it. So that a theme more is one row and the shapes it brings, and the compiler names
// the places that have to answer.
#[test]
fn nobody_else_asks_which_theme_it_is() {
    let src = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
    let mut files = Vec::new();
    sources(src, &mut files);
    files.sort();
    assert!(files.len() > 100, "{} sources under {}", files.len(), src.display());
    let (mut found, mut used, mut told) = (Vec::new(), std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for f in &files {
        let name = f.strip_prefix(src).unwrap().to_string_lossy().replace('\\', "/");
        if name == "theme.rs" {
            continue;
        }
        let t = without_tests(tokens(&std::fs::read_to_string(f).unwrap()));
        for (line, w) in &t {
            let low = w.to_ascii_lowercase();
            let names = match low.strip_prefix('"') {
                Some(text) => UiTheme::ALL.iter().any(|t| text == t.spec().id),
                None => UiTheme::ALL.iter().any(|t| low.contains(t.spec().id)),
            };
            let w = w.trim_start_matches('"');
            if !names {
                continue;
            }
            match NAMES_A_THEME.iter().position(|(file, word, _)| *file == name && *word == w) {
                Some(k) => _ = used.insert(k),
                None => found.push(format!("{name}:{line}: {w}")),
            }
        }
        for (line, what) in tells_apart(&t) {
            match TELLS_THEMES_APART.iter().position(|(file, may, _)| *file == name && *may == what) {
                Some(k) => _ = told.insert(k),
                None => found.push(format!("{name}:{line}: {what}")),
            }
        }
    }
    assert!(found.is_empty(), "these ask which theme it is: read a field of its row instead (theme.rs, spec):\n  {}", found.join("\n  "));
    let stale: Vec<_> = (0..NAMES_A_THEME.len()).filter(|k| !used.contains(k)).map(|k| NAMES_A_THEME[k]).collect();
    assert!(stale.is_empty(), "no source needs these any more: {stale:?}");
    assert_eq!(told.len(), TELLS_THEMES_APART.len(), "a line of TELLS_THEMES_APART no source needs any more");
}

// The reader of sources itself: what it must find, and what it must not take for a question.
#[test]
fn the_reader_of_sources_finds_a_question() {
    let asks = |src: &str| {
        let t = without_tests(tokens(src));
        let named = t.iter().filter(|(_, w)| w.to_ascii_lowercase().contains("gothic")).count();
        (named, tells_apart(&t).into_iter().map(|(line, what)| format!("{line}: {what}")).collect::<Vec<_>>())
    };
    assert_eq!(asks("fn f() { if ui_theme() == UiTheme::Gothic {} }"), (1, vec!["1: ui_theme compared".into(), "1: UiTheme::Gothic compared".into()]));
    assert_eq!(asks("let a = from_fn(|t| (t == UiTheme::Gothic as usize).then_some(0));"), (1, vec!["1: UiTheme::Gothic compared".into()]));
    assert_eq!(asks("let a = UiTheme::Gothic as usize != t; let b = n == UiTheme::COUNT;"), (1, vec!["1: UiTheme::Gothic compared".into()]));
    assert_eq!(asks("fn f() {\n  if 1 != a.settings.theme {}\n}"), (0, vec!["2: theme compared".into()]));
    assert_eq!(asks("let a = ui_theme() as i32 == 0;"), (0, vec!["1: ui_theme compared".into()]));
    assert_eq!(asks("match ui_theme() { t => {} }"), (0, vec!["1: a match on ui_theme".into()]));
    assert_eq!(asks("let a = [16, 22][ui_theme() as usize]; let b = MINE[theme as usize];"), (0, vec!["1: ] by ui_theme".into(), "1: MINE by theme".into()]));
    assert_eq!(asks("let a = spec().kit_number == 1; UiTheme::from_index(0);"), (0, vec!["1: kit_number compared".into(), "1: UiTheme::from_index(0)".into()]));
    // comments, strings and characters ask nothing, and neither does a test
    assert_eq!(asks("// Gothic\n/* Gothic /* == theme */ Gothic */ let a = 'G'; let b: &'static str = r#\"theme == \"Gothic\"#;").1, Vec::<String>::new());
    assert_eq!(asks("/* Gothic */ // Gothic"), (0, vec![]));
    let gated = "#[cfg(test)]\n#[rustfmt::skip]\npub(crate) fn f<A, B>(a: A) { if theme == UiTheme::Gothic {} }\n#[cfg(test)]\nuse a::{Gothic, b};\nstruct S { #[cfg(test)] gothic: bool, a: i32 }\n#[cfg(test)]\nmod tests { fn g() { gothic } }\n";
    assert_eq!(asks(gated), (0, vec![]));
    assert_eq!(asks(&format!("{gated}fn g() {{ gothic }}")).0, 1, "what stands after a test is read");
    // a theme passed on, set, kept or used for its fonts is no question
    assert_eq!(asks("ui_set_theme(theme); a.settings.theme = theme as i32; let k = (ui_theme(), 1); THEME_FONTS[ui_theme() as usize].default"), (0, vec![]));
}

// ---- a theme more is in what goes through the themes ----

fn top() -> &'static std::path::Path {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

/// The tests that draw the C build's screens against what it drew: it has the two themes and no more.
const THE_CS_THEMES: [&str; 2] = ["tests/test_share.rs", "tests/test_sheets_probe.rs"];

/// Where a source goes through some of the themes and leaves the rest out, the themes being `every`: a list of themes
/// and nothing else (UiTheme::ALL is that list), a list of more than themes that has two of them and not each, and a
/// choice between two by a yes or no.
fn leaves_a_theme_out(t: &[(usize, String)], every: &[String]) -> Vec<(usize, String)> {
    let s = |i: usize| t.get(i).map_or("", |x| x.1.as_str());
    let mut out = Vec::new();
    // (the lists open here: the line of each, the themes in it, and whether it holds anything else)
    let mut lists: Vec<(usize, std::collections::BTreeSet<String>, bool)> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if let Some(name) = named(t, i) {
            if let Some((_, names, more)) = lists.last_mut() {
                names.insert(name.to_string());
                *more |= !matches!(s(i + 3), "," | "]");
            }
            let other = named(t, i + 6).filter(|&o| o != name);
            if let (Some(other), "{", "}", "else", "{", "}") = (other, s(i.wrapping_sub(1)), s(i + 3), s(i + 4), s(i + 5), s(i + 9)) {
                out.push((t[i].0, format!("{name} or else {other}")));
            }
            i += 3;
            continue;
        }
        match s(i) {
            "[" => lists.push((t[i].0, Default::default(), false)),
            "]" => {
                if let Some((line, names, more)) = lists.pop() {
                    let left: Vec<&str> = every.iter().filter(|n| !names.contains(*n)).map(String::as_str).collect();
                    if names.len() > 1 && !more {
                        out.push((line, "a list of themes: UiTheme::ALL".into()));
                    } else if names.len() > 1 && !left.is_empty() {
                        out.push((line, format!("a list without {}", left.join(", "))));
                    }
                }
            }
            "," => {}
            _ => {
                if let Some((_, _, more)) = lists.last_mut() {
                    *more = true;
                }
            }
        }
        i += 1;
    }
    out
}

// A test that goes through the themes goes through them all, so a theme more is drawn by every one of them the day it
// is a row, and where a test has a line of its own for each theme (a theme and a font, a theme and its sizes) it fails
// here until the new one has its line.
#[test]
fn no_test_leaves_a_theme_out() {
    let every = UiTheme::ALL.map(|t| format!("{t:?}"));
    let mut files = Vec::new();
    for dir in ["src", "tests"] {
        sources(&top().join("rust").join(dir), &mut files);
    }
    files.sort();
    let (mut found, mut used) = (Vec::new(), std::collections::BTreeSet::new());
    for f in &files {
        let name = f.strip_prefix(top().join("rust")).unwrap().to_string_lossy().replace('\\', "/");
        if name == "src/theme.rs" {
            continue; // (ALL itself)
        }
        for (line, what) in leaves_a_theme_out(&tokens(&std::fs::read_to_string(f).unwrap()), &every) {
            match THE_CS_THEMES.iter().position(|file| *file == name) {
                Some(k) => _ = used.insert(k),
                None => found.push(format!("{name}:{line}: {what}")),
            }
        }
    }
    assert!(found.is_empty(), "these go through some of the themes only:\n  {}", found.join("\n  "));
    assert_eq!(used.len(), THE_CS_THEMES.len(), "a line of THE_CS_THEMES no test needs any more");
}

#[test]
fn the_reader_of_tests_finds_a_theme_left_out() {
    let every = ["Gothic", "Classic", "Third"].map(String::from);
    let out = |src: &str| leaves_a_theme_out(&tokens(src), &every).into_iter().map(|(line, what)| format!("{line}: {what}")).collect::<Vec<_>>();
    assert_eq!(out("for t in [UiTheme::Gothic, UiTheme::Classic] {}"), ["1: a list of themes: UiTheme::ALL"]);
    assert_eq!(out("const T: [UiTheme; 3] =\n  [UiTheme::Gothic, UiTheme::Classic, UiTheme::Third];"), ["2: a list of themes: UiTheme::ALL"]);
    assert_eq!(out("let l = [(UiTheme::Gothic, 0), (UiTheme::Classic, 0), (UiTheme::Classic, 1)];"), ["1: a list without Third"]);
    assert_eq!(out("ui_set_theme(if k != 0 { UiTheme::Classic } else { UiTheme::Gothic });"), ["1: Classic or else Gothic"]);
    // all of them, a list about one theme, a look's own values
    assert_eq!(out("let l = [(UiTheme::Gothic, 0), (UiTheme::Classic, 0), (UiTheme::Third, 1)];"), Vec::<String>::new());
    assert_eq!(out("let l = [(UiTheme::Classic, 0), (UiTheme::Classic, 1)]; f[UiTheme::Gothic as usize]; UiTheme::ALL[k % UiTheme::COUNT]"), Vec::<String>::new());
    assert_eq!(out("let w = if theme == UiTheme::Gothic { 80 } else { 72 };"), Vec::<String>::new());
}

// A scenario that taps the Style row either says which theme each tap brings, or runs in every theme (y_all_screens.qs)
// and goes once round them, back to the one it is in: else what it draws after it is another theme's.
#[test]
fn a_scenario_steps_the_theme_all_the_way_round() {
    let mut rounds = 0;
    for dir in ["tests/scenarios", "tests/l10n"] {
        for e in std::fs::read_dir(top().join(dir)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_none_or(|x| x != "qs") {
                continue;
            }
            let qs = std::fs::read_to_string(&p).unwrap();
            let taps = qs.lines().filter(|l| l.trim() == "tap library theme").count();
            if taps > 0 && !qs.contains("\nexpect settings.theme is ") {
                assert_eq!(taps % UiTheme::COUNT, 0, "{}: {taps} taps on the Style row, and {} themes", p.display(), UiTheme::COUNT);
                rounds += 1;
            }
        }
    }
    assert!(rounds > 0, "y_all_screens.qs goes round the themes");
}

// The rules of the share pages' stylesheets that set text go by how a page sets it (ShareType, its body's class), so a
// theme more has its bold and its command line with its row's `share_type`. A rule by a theme's name would leave it out.
#[test]
fn the_share_pages_styles_go_by_how_they_set_text() {
    let css = |name: &str| std::fs::read_to_string(top().join("web").join(name)).unwrap();
    let (studio, live) = (css("studio.css"), css("live.css"));
    for theme in UiTheme::ALL {
        let t = theme.spec();
        let class = t.share_type.class();
        for rule in [".st-cmd{font-family:", ".st-btn,"] {
            assert!(studio.contains(&format!("\n.{class} {rule}")), "{theme:?}: web/studio.css has no .{class} {rule}");
        }
        // (live.css's own rules are a family's)
        let own: &[&str] = match t.share_type {
            ShareType::Pixel => &[".ic-size{", ".sheet legend,"],
            ShareType::Family => &[],
        };
        for rule in own {
            assert!(live.contains(&format!("\n.{class} #live {rule}")), "{theme:?}: web/live.css has no .{class} #live {rule}");
        }
        for (name, css) in [("studio.css", &studio), ("live.css", &live)] {
            assert!(!css.contains(&format!(".{} ", t.id)), "web/{name} has a rule by {theme:?}'s name");
        }
    }
}

// docs/KIT.md is where an author reads what THEME and FONT answer: every theme's number stands there, and FONT's 5
// names the themes whose own faces are no family.
#[test]
fn the_packages_document_has_every_themes_number() {
    let doc = std::fs::read_to_string(top().join("docs/KIT.md")).unwrap();
    let row = |id: i32, name: &str| doc.lines().find(|l| l.starts_with(&format!("| {id} | {name} |"))).unwrap_or_else(|| panic!("docs/KIT.md has no row {id} {name}"));
    let (theme_row, font_row) = (row(32, "THEME"), row(33, "FONT"));
    for theme in UiTheme::ALL {
        let is = format!("{} {theme:?}", theme.spec().kit_number);
        assert!(theme_row.split([',', '|']).any(|part| part.trim() == is), "docs/KIT.md, THEME: \"{is}\"");
        let own = font_row.split(';').find(|part| part.trim().starts_with("5 ")).unwrap_or("");
        assert_eq!(own.contains(&format!("{theme:?}'s")), THEME_FONTS[theme as usize].default.is_none(), "docs/KIT.md, FONT 5: {theme:?}");
    }
}
