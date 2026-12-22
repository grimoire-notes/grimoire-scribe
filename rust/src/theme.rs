//! theme.rs: the themes, each one row of a table (`ThemeSpec`, issue #627), and drawing in a given one (`ui_in_theme`).
//!
//! A row is data. A measure in it is a number of pixels at 300 dpi, turned into the screen's where it is used
//! (`ui_px`). Where the themes draw a thing in another shape, the row holds a value of a small enum named for the
//! shape, and the drawing is a `match` on that value where the thing is drawn (ui.rs, globalui.rs, a screen's own
//! file) with every value named: a new value does not compile until each of those places has answered. A number that
//! belongs to a shape and not to a theme (how much larger a lozenge is than the disc it stands for) stays with the
//! drawing of that shape.
//!
//! Nobody else asks which theme it is: a place that has to know how to draw a thing reads the field that decides it,
//! `spec()` for the theme in use. rust/tests/test_theme.rs reads the sources and holds that.
//!
//! A theme more is a value of `UiTheme`, its place in `ALL` and `THEMES` here, and what each theme keeps of its own
//! elsewhere: its faces (font.rs, `THEME_FACES`) and its font's lines in settings.ini (store.rs, `THEME_FONTS`). The
//! compiler names every one of them. DESIGN.md, "The themes".

use crate::globalui::GUI_GRAY_RULE;
use crate::prelude::*;
use crate::settingsmenu::{STYLE_CLASSIC, STYLE_GOTHIC};
use std::cell::Cell;

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UiTheme {
    #[default]
    Gothic = 0,  // THEME_GOTHIC
    Classic = 1,  // THEME_CLASSIC
}
impl UiTheme {
    /// the themes (what is kept for each, a font of its own among them, is an array of this many: #618)
    pub const COUNT: usize = 2;
    /// every theme, each at its own number: the order Settings' Style row and the theme shortcut go through them in
    pub const ALL: [UiTheme; UiTheme::COUNT] = [UiTheme::Gothic, UiTheme::Classic];
    /// settings.ini's theme value (0 gothic, 1 classic) as the theme; anything else is Gothic
    pub fn from_index(i: i32) -> UiTheme {
        UiTheme::ALL.into_iter().find(|&t| t as i32 == i).unwrap_or_default()
    }
    /// The theme settings.ini's `theme=` line names (`ThemeSpec::id`), None for a name this version does not know.
    pub fn from_id(id: &[u8]) -> Option<UiTheme> {
        UiTheme::ALL.into_iter().find(|t| t.spec().id.as_bytes() == id)
    }
    /// The theme after this one, the first after the last.
    pub fn next(self) -> UiTheme {
        UiTheme::ALL[(self as usize + 1) % UiTheme::COUNT]
    }
    /// The theme's row.
    pub fn spec(self) -> &'static ThemeSpec {
        &THEMES[self as usize]
    }
}

// Every theme stands in ALL at its own number, as its row does in THEMES. (A theme added to the enum stops here until
// it has its number, and COUNT with it.)
const _: () = {
    let mut i = 0;
    while i < UiTheme::COUNT {
        let at = match UiTheme::ALL[i] {
            UiTheme::Gothic => 0,
            UiTheme::Classic => 1,
        };
        assert!(at == i && UiTheme::ALL[i] as usize == i, "UiTheme::ALL is in the order of the themes' numbers");
        i += 1;
    }
};

// ---- the shapes a row chooses between ----

/// The corners of every box ui.rs's `ui_frame` draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corners {
    /// cut off at 45 degrees
    Cut,
    Round,
}

/// What a box has beside its outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// nothing
    Plain,
    /// a thinner line inside it, as a carved panel has
    Carved,
}

/// The ends of a control as wide as its words: a chip, a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ends {
    /// corners of this radius
    Corner(f32),
    /// corners of half its height: a pill
    Half,
}

/// The mark before a line of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bullet {
    Lozenge,
    Disc,
}

/// A checkbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checkbox {
    /// a lozenge, a smaller one filled inside it when ticked
    Lozenge,
    /// a square, black with a check when ticked
    Square,
}

/// A slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderShape {
    /// a groove of two hairlines, filled up to a lozenge
    Groove,
    /// a round gray track, black up to a round knob
    Track,
}

/// A rule across a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// one line
    Single,
    /// a thick line over a thin one, as a printer's rule
    ThickOverThin,
}

/// The mark between a page's two main parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionBreak {
    /// a rule broken by lozenges (`ui_ornament`)
    Ornament,
    /// one thin gray line
    Line,
}

/// Where a sheet has its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetTitle {
    /// in the middle, over an ornament
    Centred,
    /// at the left
    Left,
}

/// The mark at the top of a sheet that slides up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grabber {
    Lozenge,
    Bar,
}

/// A button of the kit with a label (globalui.rs, `gui_button`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KitButton {
    /// ui.rs's button: its label under its icon, or beside it in a row of actions
    Framed,
    /// a pill, its label beside its icon
    Pill,
}

/// A button of the kit with an icon alone (globalui.rs, `gui_icon_button`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconButton {
    /// ui.rs's button
    Framed,
    /// a smaller icon in a frame with the corners of the kit's cards
    Card,
}

/// What a page's title too long for its room does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LongTitle {
    /// shrinks no further than a sheet's title, then is cut short as a name is
    Cut,
    /// shrinks to the small size, as any text does
    Shrinks,
}

/// How the share pages set their text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareType {
    /// in the pixel faces: a design pixel is a whole number of the screen's (a script sees to it), and bold is a
    /// shadow one design pixel to the right
    Pixel,
    /// in the family chosen for the theme, its Bold for bold
    Family,
}

// ---- a row ----

/// What a theme decides, a field for each decision. Pixels are at 300 dpi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeSpec {
    // its names
    /// its name in settings.ini (`theme=`)
    pub id: &'static str,
    /// Settings' Style row while it is in use (a msgid)
    pub style_row: &'static str,
    /// the number a package knows it by (the kit's THEME, an app's `theme`)
    pub kit_number: i32,

    // boxes
    /// the corners of every framed box, and of a chip's and a toast's ends
    pub corners: Corners,
    /// a button's corners (`ui_button`)
    pub button_corner: f32,
    /// a button's inside, where it is large enough for a line there, and a name's tag on the map, drawn as a button is
    pub button_edge: Edge,
    /// how much higher than at the bottom of a button the label under an icon stands
    pub button_label_lift: f32,
    /// the corners of a card of Settings (`ui_card`), and what a package's own frames have (the kit's RADIUS)
    pub card_corner: f32,
    /// the corners of the kit's surfaces (`gui_radius`): the Library's and the Store's cards, an app's square, a popup
    pub surface_corner: f32,
    /// a chosen surface's inside (`gui_surface`)
    pub surface_edge: Edge,
    /// the corners of a name's tag on the map
    pub name_tag_corner: f32,
    /// the corners of the status bar's battery, in the drawing's own pixels (it is 34 of them high)
    pub battery_corner: i32,

    // the kit's controls
    /// a button with a label: the package manager's actions, a package's own
    pub kit_button: KitButton,
    /// a button with an icon alone: a header's
    pub icon_button: IconButton,
    /// a filter's chip: the home's, the Store's
    pub chip_ends: Ends,
    /// a text field
    pub field_ends: Ends,
    /// the gray of a text field's outline
    pub field_outline: u8,
    /// a select: the home's Sort
    pub select_ends: Ends,
    /// a tag on a package's card in the Store
    pub tag_ends: Ends,
    /// the corners of the + button (`gui_fab`)
    pub fab_corner: f32,
    /// its inside
    pub fab_edge: Edge,
    /// the corners of the row chosen in a popup
    pub popup_row_corner: f32,
    /// the corners of a row of a sheet that slides up
    pub slide_row_corner: f32,
    /// the corners of a tooltip
    pub tooltip_corner: f32,

    // marks and rules
    /// the dots of What's new's lists, and of the home's Show All
    pub bullet: Bullet,
    pub checkbox: Checkbox,
    pub slider: SliderShape,
    /// a rule across a page (`ui_rule`): under the Pages view's header, a page's title rule and foot rule
    pub rule: Rule,
    /// the weight of a page's title rule and foot rule (the thick line's, where there are two)
    pub page_rule: f32,
    /// between the home's apps and its notebooks
    pub section_break: SectionBreak,

    // sheets
    /// a sheet's corners (`ui_sheet`), exactly: no deeper where they are cut
    pub sheet_corner: f32,
    /// a sheet's inside
    pub sheet_edge: Edge,
    /// the height of a sheet's title band
    pub sheet_title_h: f32,
    /// where the title stands in it, and what a sheet puts beside it
    pub sheet_title: SheetTitle,
    /// the face of a sheet's title, and of the Smart shapes menu's
    pub sheet_title_face: FontFace,
    /// from a sheet's edge to what it holds, under a title
    pub sheet_inset: f32,
    /// the same in a sheet with no title: a question
    pub sheet_bare_inset: f32,
    /// from the top of a sheet to a button in its title band (Stickers' Edit and New pixel art)
    pub sheet_button_top: f32,
    /// from a sheet's side to that button
    pub sheet_button_side: f32,
    /// the inside of a sheet that slides up (`gui_slide_up`)
    pub slide_edge: Edge,
    /// the mark at its top
    pub slide_grabber: Grabber,
    /// its title's size, in sheets' title sizes
    pub slide_title: f32,
    /// a toast's inside
    pub toast_edge: Edge,
    /// from a toast's end to its text
    pub toast_inset: f32,

    // words
    /// the size of a page's title, in sheets' title sizes (`gui_page_title`; the kit's DISPLAY text)
    pub page_title: f32,
    /// what one too long for its room does
    pub long_title: LongTitle,
    /// the face of a name under a card in the Library, and of the chosen one under a tile of Templates
    pub card_name: FontFace,

    // the share pages (httpd.rs)
    /// the class of a page's body, which web/studio.css and web/live.css go by
    pub share_class: &'static str,
    /// how the pages set their text
    pub share_type: ShareType,
}

/// Carved stone and blackletter: cut corners, a second line inside a panel, printer's rules, lozenges.
const GOTHIC: ThemeSpec = ThemeSpec {
    id: "gothic",
    style_row: STYLE_GOTHIC,
    kit_number: 0,

    corners: Corners::Cut,
    button_corner: 16.0,
    button_edge: Edge::Carved,
    button_label_lift: 6.0, // (clear of the line inside)
    card_corner: 16.0,
    surface_corner: 16.0,
    surface_edge: Edge::Carved,
    name_tag_corner: 10.0,
    battery_corner: 5,

    kit_button: KitButton::Framed,
    icon_button: IconButton::Framed,
    chip_ends: Ends::Corner(14.0),
    field_ends: Ends::Corner(14.0),
    field_outline: 0,
    select_ends: Ends::Corner(14.0),
    tag_ends: Ends::Corner(10.0),
    fab_corner: 18.0,
    fab_edge: Edge::Carved,
    popup_row_corner: 12.0,
    slide_row_corner: 14.0,
    tooltip_corner: 12.0,

    bullet: Bullet::Lozenge,
    checkbox: Checkbox::Lozenge,
    slider: SliderShape::Groove,
    rule: Rule::ThickOverThin,
    page_rule: 4.0,
    section_break: SectionBreak::Ornament,

    sheet_corner: 34.0,
    sheet_edge: Edge::Carved,
    sheet_title_h: 130.0,
    sheet_title: SheetTitle::Centred,
    sheet_title_face: FontFace::Title,
    sheet_inset: 40.0,
    sheet_bare_inset: 44.0,
    sheet_button_top: 24.0,
    sheet_button_side: 44.0,
    slide_edge: Edge::Carved,
    slide_grabber: Grabber::Lozenge,
    slide_title: 1.0,
    toast_edge: Edge::Carved,
    toast_inset: 50.0, // (clear of the pointed ends)

    page_title: 1.75,
    long_title: LongTitle::Cut,
    // (its overprinted bold turns a name in capitals into a solid black bar)
    card_name: FontFace::Regular,

    share_class: "gothic",
    share_type: ShareType::Pixel,
};

/// Rounded and plain: one line round a box, pills, discs.
const CLASSIC: ThemeSpec = ThemeSpec {
    id: "classic",
    style_row: STYLE_CLASSIC,
    kit_number: 1,

    corners: Corners::Round,
    button_corner: 22.0,
    button_edge: Edge::Plain,
    button_label_lift: 0.0,
    card_corner: 22.0,
    surface_corner: 24.0,
    surface_edge: Edge::Plain,
    name_tag_corner: 14.0,
    battery_corner: 10,

    kit_button: KitButton::Pill,
    icon_button: IconButton::Card,
    chip_ends: Ends::Half,
    field_ends: Ends::Half,
    field_outline: GUI_GRAY_RULE,
    select_ends: Ends::Half,
    tag_ends: Ends::Half,
    fab_corner: 24.0, // (its cards' and buttons' corners, #332: it was a disc)
    fab_edge: Edge::Plain,
    popup_row_corner: 18.0,
    slide_row_corner: 20.0,
    tooltip_corner: 16.0,

    bullet: Bullet::Disc,
    checkbox: Checkbox::Square,
    slider: SliderShape::Track,
    rule: Rule::Single,
    page_rule: 3.0,
    section_break: SectionBreak::Line,

    sheet_corner: 24.0,
    sheet_edge: Edge::Plain,
    sheet_title_h: 120.0,
    sheet_title: SheetTitle::Left,
    sheet_title_face: FontFace::Bold,
    sheet_inset: 36.0,
    sheet_bare_inset: 36.0,
    sheet_button_top: 16.0,
    sheet_button_side: 36.0,
    slide_edge: Edge::Plain,
    slide_grabber: Grabber::Bar,
    slide_title: 0.72,
    toast_edge: Edge::Plain,
    toast_inset: 30.0,

    page_title: 1.1,
    long_title: LongTitle::Shrinks,
    card_name: FontFace::Bold,

    share_class: "classic",
    share_type: ShareType::Family,
};

/// The rows, by UiTheme.
static THEMES: [ThemeSpec; UiTheme::COUNT] = [GOTHIC, CLASSIC];

// ---- the theme in use ----

thread_local! {
    static G_THEME: Cell<UiTheme> = const { Cell::new(UiTheme::Gothic) };
}

/// also switches the fonts (to the theme's own, or the font chosen for it)
pub fn ui_set_theme(t: UiTheme) {
    G_THEME.set(t);
    font_set_theme(t);
}
pub fn ui_theme() -> UiTheme {
    G_THEME.get()
}
/// The row of the theme in use.
pub fn spec() -> &'static ThemeSpec {
    ui_theme().spec()
}

/// `f` run in `theme`, whatever theme and font are in use: that theme's row, and its text in its own faces, never in a
/// font chosen for it. What was in use is in use again after it, also when `f` panics, and one may be run inside
/// another. Nothing is loaded for it, and nothing leaves the glyph cache but what a full cache drops.
///
/// It is for a page drawn as its owner has it, over screens in the theme of whoever looks at it (no screen does so
/// yet). `f` draws: a family set in it is taken back with the rest, but a font file set or let go in it
/// (`font_set_own`, `font_set_sample`) is not.
pub fn ui_in_theme<R>(theme: UiTheme, f: impl FnOnce() -> R) -> R {
    // (put back as it is dropped: at the end, or as a panic goes past)
    struct Before {
        theme: UiTheme,
        fonts: FontsInUse,
    }
    impl Drop for Before {
        fn drop(&mut self) {
            G_THEME.set(self.theme);
            font_use_again(self.fonts);
        }
    }
    let _before = Before { theme: G_THEME.replace(theme), fonts: font_use_theme(theme, THEME_FONTS[theme as usize].default) };
    f()
}

/// Tests: what `draw` draws on a white canvas of w by h px in each theme, at 300, 212 and 331 dpi, as CRC-32s
/// ([density][theme]): the private pieces of a screen that ask the theme, held to values recorded before the themes
/// were rows of a table (rust/tests/test_theme.rs does the same for ui.rs's and globalui.rs's elements).
#[cfg(test)]
pub(crate) fn theme_crcs(w: i32, h: i32, draw: impl Fn(&mut Canvas)) -> [[u32; UiTheme::COUNT]; 3] {
    assert_eq!(font_init(), 0);
    let was = ui_theme();
    let crcs = [300.0, 212.0, 331.0].map(|dpi| {
        ui_init(dpi);
        UiTheme::ALL.map(|theme| {
            ui_set_theme(theme);
            let mut c = Canvas::default();
            assert_eq!(canvas_init(&mut c, w, h), 0);
            canvas_fill(&mut c, Rect::new(0, 0, w, h), 255);
            draw(&mut c);
            let mut crc = !0u32;
            for y in 0..h as usize {
                for &b in &c.px[y * c.stride as usize..][..w as usize] {
                    crc ^= b as u32;
                    for _ in 0..8 {
                        crc = if crc & 1 != 0 { 0xEDB88320 ^ (crc >> 1) } else { crc >> 1 };
                    }
                }
            }
            canvas_free(&mut c);
            !crc
        })
    });
    ui_init(300.0);
    ui_set_theme(was);
    crcs
}
