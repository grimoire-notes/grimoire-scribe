// test_theme: every element whose drawing or measures a theme decides (ui.rs, globalui.rs), drawn in both themes at
// three densities, against CRC-32s recorded on 65ab28c9, before the themes became rows of a table (theme.rs, #627).
// A density away from 300 dpi is here for the rounding: a measure that is split or added up in another order lands on
// another pixel there. Record again (only for a change that means to look different) with
//   GRIMOIRE_GOLDEN_PRINT=1 cargo test --test test_theme -- --nocapture
mod testlib;
use grimoire::globalui::*;
use grimoire::prelude::*;
use testlib::*;

/// The machine the values were recorded on (test_golden.rs: another one's floats round otherwise in places).
const GOLDEN_HOST: bool = cfg!(all(target_arch = "aarch64", target_os = "macos"));

const DENSITIES: [f32; 3] = [300.0, 212.0, 331.0];
const THEMES: [(UiTheme, &str); 2] = [(UiTheme::Gothic, "gothic"), (UiTheme::Classic, "classic")];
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

type Scene = (&'static str, fn(&mut Sheet));
const SCENES: [Scene; 10] = [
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

/// Recorded on 65ab28c9 (macOS, arm64): by density, then theme, then scene.
const K_CRC: [[[u32; SCENES.len()]; THEMES.len()]; DENSITIES.len()] = [
    [
        // 300 dpi: Gothic, Classic
        [
            0x22ad495a, 0xfdb76152, 0x91d53196, 0xa459c349, 0x0615f029,
            0xc4b25464, 0x5f05458d, 0x26ca6ba8, 0x3c4e9d21, 0x1bf4b30c,
        ],
        [
            0xcbeb648e, 0x521d87b3, 0xd51c4c52, 0x38b964ce, 0x60b4f779,
            0x2d54a245, 0xe1ba8f52, 0x242cfe92, 0x4fee9bc5, 0xea0c60de,
        ],
    ],
    [
        // 212 dpi: Gothic, Classic
        [
            0x784be161, 0x610dafbe, 0xe84d812d, 0x6485f941, 0x5fafdc92,
            0xb813ce8e, 0x6fc7278b, 0x52f61bae, 0x6e1a4b38, 0xa789f15a,
        ],
        [
            0x8f20ae73, 0xfd04835d, 0xe1c50d21, 0xfd3752d7, 0x36150ec5,
            0x6eff722b, 0x2286ec96, 0xf6b0fece, 0x2f1dad22, 0x7ffd05d0,
        ],
    ],
    [
        // 331 dpi: Gothic, Classic
        [
            0x75c88046, 0xff5c1e9f, 0x0150b131, 0x4784403e, 0x5fd2a920,
            0x67599723, 0x6ea28dcd, 0x79770cdf, 0x556ef28d, 0x29746e2c,
        ],
        [
            0x47b43914, 0x0c42c490, 0x4587e5b9, 0x70b5327e, 0x7c1de4b9,
            0xcff20e4b, 0x13ff7c0a, 0x12fe70d5, 0x5d805787, 0xf2cb4662,
        ],
    ],
];

fn every_element_draws_what_it_drew() {
    let print = std::env::var_os("GRIMOIRE_GOLDEN_PRINT").is_some();
    for (d, dpi) in DENSITIES.into_iter().enumerate() {
        ui_init(dpi);
        for (t, (theme, name)) in THEMES.into_iter().enumerate() {
            ui_set_theme(theme);
            let got = SCENES.map(|(_, scene)| crc_of(scene));
            if print {
                println!("    // {dpi} dpi, {name}\n    {got:#010x?}");
                continue;
            }
            for (k, (scene, _)) in SCENES.iter().enumerate() {
                if GOLDEN_HOST && got[k] != K_CRC[d][t][k] {
                    eprintln!("  {scene}, {name}, {dpi} dpi: {:#010x}, recorded {:#010x}", got[k], K_CRC[d][t][k]);
                    check!(false);
                }
            }
        }
    }
    ui_init(300.0);
    ui_set_theme(UiTheme::Gothic);
}

#[test]
fn test_theme() {
    i18n_apply("en");
    assert_eq!(font_init(), 0);
    run!(every_element_draws_what_it_drew);
    done();
}
