//! theme.rs: the themes, each one row of a table (`ThemeSpec`, issue #627), and drawing in a given one (`ui_in_theme`)
//! or in a whole given look (`ui_in_look`, issue #659).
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
use crate::settingsmenu::{STYLE_CLASSIC, STYLE_GOTHIC, STYLE_RETRO};
use std::cell::Cell;

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UiTheme {
    #[default]
    Gothic = 0,  // THEME_GOTHIC
    Classic = 1,  // THEME_CLASSIC
    /// the Rust build's own (2.5, issue #638)
    Retro = 2,
}
impl UiTheme {
    /// the themes (what is kept for each, a font of its own among them, is an array of this many: #618)
    pub const COUNT: usize = 3;
    /// every theme, each at its own number: the order Settings' Style row and the theme shortcut go through them in
    pub const ALL: [UiTheme; UiTheme::COUNT] = [UiTheme::Gothic, UiTheme::Classic, UiTheme::Retro];
    /// settings.ini's theme value (0 gothic, 1 classic, 2 retro) as the theme; anything else is Gothic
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
            UiTheme::Retro => 2,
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
    /// none: a box is its rectangle, its lines whole units (`ui_unit`)
    Square,
}

/// How a box stands out of what is under it: a card, a row, a button, a field, a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relief {
    /// it does not: one line round it
    Flat,
    /// a panel lifted off it: a line one unit wide, and a heavy black edge at the bottom and the right. What is set
    /// into it, a field or a value, has the heavy edge at the top and the left (ui.rs, `ui_box` and `ui_well`)
    Bevel,
}

/// The edge of a `Relief::Bevel` that the light falls on: a raised box's top and left, a well's bottom and right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightEdge {
    /// not drawn
    Bare,
    /// a line of dots along the inside of it, one unit in every two
    Dotted,
}

/// What a sheet casts on the screen behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// nothing
    Bare,
    /// a band beside its bottom and its right, black and white in a checker of one unit (ui.rs, `ui_sheet_box`)
    Checker,
}

/// What a screen's chrome lies on (globalui.rs, `gui_ground`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// white, as a page is
    Paper,
    /// white with a dot in every eighth square unit; the page is a raised panel on it, and the status bar's items are
    /// in wells
    Dots,
}

/// The grays of the chrome: muted text, a light line, a control that does nothing now (ui.rs, `ui_gray`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grays {
    /// as they are
    Shown,
    /// none: text and lines are black, a tint is white, and a control that does nothing now is black cut by a checker
    /// in an outline of dots
    Cut,
}

/// The icons (ui.rs, `ui_icon`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icons {
    /// the icon font's glyphs, smooth at their edges
    Glyph,
    /// pictures of 13 by 13 pixels, each a whole number of the screen's (pixelicons.rs)
    Picture,
}

/// What the chrome draws that is no box and no letter: a line at a slope, a disc, a folder's picture (ui.rs, `ui_poly`,
/// `ui_disc`, `ui_whole`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strokes {
    /// smooth at its edges
    Smooth,
    /// squares of one unit, black or white
    Whole,
}

/// What a box has beside its outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// nothing
    Plain,
    /// a thinner line inside it, as a carved panel has
    Carved,
}

/// A line of a list: a setting, a file, a choice of a menu (ui.rs, `ui_row_box`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowShape {
    /// a card of its own
    Card,
    /// no box: white over a line of dots, and black when it is the chosen one. What is pressed (a button, a question's
    /// answers) and what holds a value still has its box, and a list that is one choice is one well (`ui_row_well`)
    Ruled,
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
    /// a square of whole units
    Block,
}

/// A checkbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checkbox {
    /// a lozenge, a smaller one filled inside it when ticked
    Lozenge,
    /// a square, black with a check when ticked (`ui_tick_box`: set into the page where a box has relief)
    Square,
}

/// A slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderShape {
    /// a groove of two hairlines, filled up to a lozenge
    Groove,
    /// a round gray track, black up to a round knob
    Track,
    /// a square bar, black up to a raised square knob
    Bar,
}

/// A rule across a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// one line
    Single,
    /// a thick line over a thin one, as a printer's rule
    ThickOverThin,
    /// a groove cut into the page: a line of one unit over a line of dots
    Etched,
}

/// The light rule: under a table's head row, between two rows (`gui_hair_rule`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HairRule {
    /// a thin gray line
    Gray,
    /// a line of dots, one unit in every two
    Dotted,
}

/// The mark between a page's two main parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionBreak {
    /// a rule broken by lozenges (`ui_ornament`)
    Ornament,
    /// one thin gray line
    Line,
    /// a groove cut into the page, as `Rule::Etched`
    Etched,
}

/// Where a sheet has its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetTitle {
    /// in the middle, over an ornament
    Centred,
    /// at the left
    Left,
    /// in the middle and larger (`sheet_title_size`), over a groove (`Rule::Etched`)
    CentredEtched,
}

/// The mark at the top of a sheet that slides up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grabber {
    Lozenge,
    Bar,
    /// a short groove
    Etched,
}

/// A button of the kit with a label (globalui.rs, `gui_button`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KitButton {
    /// ui.rs's button: its label under its icon, or beside it in a row of actions
    Framed,
    /// a pill, its label beside its icon
    Pill,
    /// ui.rs's box for a button (`ui_state_box`), its label beside its icon
    Block,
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

/// The face of the chrome's text in columns: the notes' editor's lines, code in a note, a font file's name (ui.rs,
/// `ui_mono`). A page's own labels are in Terminess in every theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mono {
    /// Terminess, whatever the font
    Fixed,
    /// the text's own, drawn as the rest of the text is, where its letters are all as wide; Terminess where they are not
    Text,
}

/// What the labels of a list, a menu or a row of choices do when some of them are too long for their place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelFit {
    /// each takes the size it needs by itself: a size down is hardly seen
    Each,
    /// they stay one size: a long one takes a second line where its row is high enough, and choices side by side are all
    /// as small as the longest needs (a pixel font's sizes are whole steps, and one of them in a list is a fault)
    Together,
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
impl ShareType {
    /// The class of a page's body, which the rules of web/studio.css and web/live.css that set text go by.
    pub fn class(self) -> &'static str {
        match self {
            ShareType::Pixel => "pixel",
            ShareType::Family => "family",
        }
    }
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
    /// how a box stands out of the page
    pub relief: Relief,
    /// the edge of it that the light falls on
    pub light_edge: LightEdge,
    /// what a sheet casts beside it
    pub sheet_shade: Shade,
    /// what the chrome lies on: the status bar's strip, and round a page
    pub ground: Ground,
    /// what the chrome's grays are drawn as
    pub grays: Grays,
    /// what the icons are
    pub icons: Icons,
    /// the lines at a slope, the discs and the folders' pictures
    pub strokes: Strokes,
    /// a button's corners (`ui_button`)
    pub button_corner: f32,
    /// a button's inside, where it is large enough for a line there, and a name's tag on the map, drawn as a button is
    pub button_edge: Edge,
    /// how much higher than at the bottom of a button the label under an icon stands
    pub button_label_lift: f32,
    /// a line of a list
    pub rows: RowShape,
    /// the corners of a card of Settings (`ui_card`), and what a package's own frames have (the kit's RADIUS)
    pub card_corner: f32,
    /// the corners of the kit's surfaces (`gui_radius`): the Library's and the Store's cards, an app's square, a popup
    pub surface_corner: f32,
    /// a chosen surface's inside (`gui_surface`)
    pub surface_edge: Edge,
    /// the corners of a name's tag on the map
    pub name_tag_corner: f32,
    /// the size of every text of the status bar, on the medium bar
    pub status_text: f32,
    /// the corners of the status bar's battery, in the drawing's own pixels (it is 34 of them high)
    pub battery_corner: i32,

    // the kit's controls
    /// a button with a label: the package manager's actions, a package's own
    pub kit_button: KitButton,
    /// a button with an icon alone: a header's
    pub icon_button: IconButton,
    /// how much of the inside of a low control its label's line takes: a chip's, and a button's with its icon beside it
    pub label_fill: f32,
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
    /// the light rule
    pub hair_rule: HairRule,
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
    /// its size, in sheets' title sizes, where it has the room; the title size where it has not
    pub sheet_title_size: f32,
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
    /// the face of a count under a paged list, and of the Store's tags
    pub count_face: FontFace,
    /// the face of text in columns
    pub mono: Mono,
    /// how a list's labels come down in size
    pub label_fit: LabelFit,
    /// the size of the profile page's text, and of the names under what it shows: the pixel faces draw in whole steps, so
    /// what reads alike is another number in each
    pub page_body: f32,
    pub page_caption: f32,

    // the share pages (httpd.rs)
    /// how the pages set their text: their fonts, and the rules of web/studio.css and web/live.css for them
    pub share_type: ShareType,
}

/// Carved stone and blackletter: cut corners, a second line inside a panel, printer's rules, lozenges.
const GOTHIC: ThemeSpec = ThemeSpec {
    id: "gothic",
    style_row: STYLE_GOTHIC,
    kit_number: 0,

    corners: Corners::Cut,
    relief: Relief::Flat,
    light_edge: LightEdge::Bare,
    sheet_shade: Shade::Bare,
    ground: Ground::Paper,
    grays: Grays::Shown,
    icons: Icons::Glyph,
    strokes: Strokes::Smooth,
    button_corner: 16.0,
    button_edge: Edge::Carved,
    button_label_lift: 6.0, // (clear of the line inside)
    rows: RowShape::Card,
    card_corner: 16.0,
    surface_corner: 16.0,
    surface_edge: Edge::Carved,
    name_tag_corner: 10.0,
    status_text: 38.0,
    battery_corner: 5,

    kit_button: KitButton::Framed,
    icon_button: IconButton::Framed,
    label_fill: 0.46,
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
    hair_rule: HairRule::Gray,
    page_rule: 4.0,
    section_break: SectionBreak::Ornament,

    sheet_corner: 34.0,
    sheet_edge: Edge::Carved,
    sheet_title_h: 130.0,
    sheet_title: SheetTitle::Centred,
    sheet_title_face: FontFace::Title,
    sheet_title_size: 1.0,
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
    count_face: FontFace::Fixed,
    mono: Mono::Fixed,
    label_fit: LabelFit::Each,
    page_body: 40.0, // (two of the screen's pixels for one of Jersey 10's: at 44 it is three)
    page_caption: 34.0,

    share_type: ShareType::Pixel,
};

/// Rounded and plain: one line round a box, pills, discs.
const CLASSIC: ThemeSpec = ThemeSpec {
    id: "classic",
    style_row: STYLE_CLASSIC,
    kit_number: 1,

    corners: Corners::Round,
    relief: Relief::Flat,
    light_edge: LightEdge::Bare,
    sheet_shade: Shade::Bare,
    ground: Ground::Paper,
    grays: Grays::Shown,
    icons: Icons::Glyph,
    strokes: Strokes::Smooth,
    button_corner: 22.0,
    button_edge: Edge::Plain,
    button_label_lift: 0.0,
    rows: RowShape::Card,
    card_corner: 22.0,
    surface_corner: 24.0,
    surface_edge: Edge::Plain,
    name_tag_corner: 14.0,
    status_text: 38.0,
    battery_corner: 10,

    kit_button: KitButton::Pill,
    icon_button: IconButton::Card,
    label_fill: 0.46,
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
    hair_rule: HairRule::Gray,
    page_rule: 3.0,
    section_break: SectionBreak::Line,

    sheet_corner: 24.0,
    sheet_edge: Edge::Plain,
    sheet_title_h: 120.0,
    sheet_title: SheetTitle::Left,
    sheet_title_face: FontFace::Bold,
    sheet_title_size: 1.0,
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
    count_face: FontFace::Fixed,
    mono: Mono::Fixed,
    label_fit: LabelFit::Each,
    page_body: 44.0,
    page_caption: 34.0,

    share_type: ShareType::Family,
};

/// Square panels in black and white alone, drawn in whole pixels as large as `ui_unit`: raised by a heavy edge at the
/// bottom and the right, wells for what they hold, a desk of dots under them, pixel type.
const RETRO: ThemeSpec = ThemeSpec {
    id: "retro",
    style_row: STYLE_RETRO,
    kit_number: 2,

    corners: Corners::Square,
    relief: Relief::Bevel,
    light_edge: LightEdge::Dotted,
    sheet_shade: Shade::Checker,
    ground: Ground::Dots,
    grays: Grays::Cut,
    icons: Icons::Picture,
    strokes: Strokes::Whole,
    button_corner: 0.0,
    button_edge: Edge::Plain,
    button_label_lift: 0.0,
    rows: RowShape::Ruled,
    card_corner: 0.0,
    surface_corner: 0.0,
    surface_edge: Edge::Plain,
    name_tag_corner: 0.0,
    status_text: 40.0, // (three of the screen's pixels for one of Cozette's on the small bar too)
    battery_corner: 0,

    kit_button: KitButton::Block,
    icon_button: IconButton::Framed,
    label_fill: 0.72, // (its capitals are eight of its line's thirteen pixels high: three of the screen's for one)
    chip_ends: Ends::Corner(0.0),
    field_ends: Ends::Corner(0.0),
    field_outline: 0,
    select_ends: Ends::Corner(0.0),
    tag_ends: Ends::Corner(0.0),
    fab_corner: 0.0,
    fab_edge: Edge::Plain,
    popup_row_corner: 0.0,
    slide_row_corner: 0.0,
    tooltip_corner: 0.0,

    bullet: Bullet::Block,
    checkbox: Checkbox::Square,
    slider: SliderShape::Bar,
    rule: Rule::Etched,
    hair_rule: HairRule::Dotted,
    page_rule: 4.0,
    section_break: SectionBreak::Etched,

    sheet_corner: 0.0,
    sheet_edge: Edge::Plain,
    sheet_title_h: 130.0,
    sheet_title: SheetTitle::CentredEtched,
    sheet_title_face: FontFace::Title,
    sheet_title_size: 1.4,
    sheet_inset: 40.0,
    sheet_bare_inset: 44.0,
    sheet_button_top: 20.0,
    sheet_button_side: 52.0, // (clear of the shade and the heavy edge)
    slide_edge: Edge::Plain,
    slide_grabber: Grabber::Etched,
    slide_title: 1.0,
    toast_edge: Edge::Plain,
    toast_inset: 30.0,

    page_title: 1.75,
    long_title: LongTitle::Shrinks,
    card_name: FontFace::Regular,
    count_face: FontFace::Regular,
    mono: Mono::Text,
    label_fit: LabelFit::Together,
    page_body: 44.0,
    page_caption: 40.0,

    share_type: ShareType::Family, // (Cozette is one of font.rs's families, or the one chosen)
};

/// The rows, by UiTheme.
static THEMES: [ThemeSpec; UiTheme::COUNT] = [GOTHIC, CLASSIC, RETRO];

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
/// font chosen for it. What was in use is in use again after it, also when `f` panics (a release build ends there), and
/// one may be run inside another. Nothing is loaded for it, and nothing leaves the glyph cache but what a full cache drops.
///
/// `f` draws: a family set in it is taken back with the rest, but a font file set or let go in it (`font_set_own`,
/// `font_set_sample`) is not. A page drawn as its owner has it, with the font they chose and at a density of its own, is
/// `ui_in_look`'s.
pub fn ui_in_theme<R>(theme: UiTheme, f: impl FnOnce() -> R) -> R {
    ui_in_look(theme, None, ui_dpi(), f)
}

/// `f` run in a whole look: `theme`'s row, its text in `family` (font.rs FONT_FAMILIES; None, or one this device does not
/// have, is the theme's own) and the measures of a screen of `dpi`. It is for a page that looks as its owner has it on
/// whatever device and in whatever theme it is looked at, and it keeps ui_in_theme's word: what was in use is in use again
/// after it, after a panic too, it nests, and it loads nothing.
///
/// The rooms in a box, the heights of a rule and every length come from the look, so what is drawn in one must be laid
/// out in the same one, and what is not the page's (a header, a button, a toast) is drawn outside it.
pub fn ui_in_look<R>(theme: UiTheme, family: Option<usize>, dpi: f32, f: impl FnOnce() -> R) -> R {
    // (put back as it is dropped: at the end, or as a panic goes past)
    struct Before {
        theme: UiTheme,
        fonts: FontsInUse,
        dpi: f32,
    }
    impl Drop for Before {
        fn drop(&mut self) {
            G_THEME.set(self.theme);
            font_use_again(self.fonts);
            ui_init(self.dpi);
        }
    }
    let family = family.filter(|&k| k < FONT_FAMILIES.len()).or(THEME_FONTS[theme as usize].default);
    let _before = Before { theme: G_THEME.replace(theme), fonts: font_use_theme(theme, family), dpi: ui_dpi() };
    ui_init(dpi);
    f()
}

/// Tests: what `draw` draws on a white canvas of w by h px in each theme, at 300, 212 and 331 dpi, as CRC-32s
/// ([density][theme]): the private pieces of a screen that ask the theme, held to values recorded before the themes
/// were rows of a table (rust/tests/test_theme.rs does the same for ui.rs's and globalui.rs's elements). What comes back
/// is for the caller's own table, which has the two themes of that time; the theme after them is held here, as `name`, to
/// rust/tests/theme_values/retro.rs.
#[cfg(test)]
pub(crate) fn theme_crcs(name: &str, w: i32, h: i32, draw: impl Fn(&mut Canvas)) -> [[u32; 2]; 3] {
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
    values::retro_holds(name, crcs.map(|c| c[UiTheme::Retro as usize]));
    crcs.map(|c| [c[UiTheme::Gothic as usize], c[UiTheme::Classic as usize]])
}

#[cfg(test)]
#[path = "../tests/theme_values/retro.rs"]
mod values;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::globalui::*;
    use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

    /// A drawing that has every face and most of the shapes a row decides, as its pixels.
    fn drawing() -> Vec<u8> {
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 1240, 1000), 0);
        canvas_fill(&mut c, Rect::new(0, 0, 1240, 1000), 255);
        ui_sheet(&mut c, Rect::new(10, 10, 600, 500), "Notebook");
        for (k, f) in [FontFace::Regular, FontFace::Bold, FontFace::Title, FontFace::Caps, FontFace::Fixed, FontFace::FixedBold].into_iter().enumerate() {
            font_draw_left(&mut c, f, 44.0, Rect::new(60, 160 + 55 * k as i32, 500, 50), "Hamburg 12", 0);
        }
        gui_page_title(&mut c, Rect::new(640, 20, 580, 110), "Library");
        gui_title_rule(&mut c, 640, 1220, 140);
        ui_button(&mut c, Rect::new(640, 170, 280, 140), IconKind::Gear, "Settings", ButtonStyle::Plain);
        gui_button(&mut c, Rect::new(940, 170, 280, 100), IconKind::Check, "Done", ButtonStyle::Primary);
        gui_chip(&mut c, Rect::new(640, 340, 200, 88), "All", true);
        gui_text_field(&mut c, Rect::new(860, 340, 360, 100), IconKind::Search, "ink", "Find");
        ui_checkbox(&mut c, Rect::new(640, 450, 560, 90), "Pinch zoom", true);
        ui_toast(&mut c, Rect::new(0, 520, 1240, 480), "Saved.");
        let px = (0..1000).flat_map(|y| c.px[y * c.stride as usize..][..1240].to_vec()).collect();
        canvas_free(&mut c);
        px
    }

    /// What is in use: the theme, the font as `font_look` numbers it, each theme's family, whether there is a font of the
    /// owner's own, and a line of text as it is drawn now.
    fn in_use() -> (UiTheme, usize, Vec<Option<usize>>, bool, Vec<u8>) {
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 700, 80), 0);
        canvas_fill(&mut c, Rect::new(0, 0, 700, 80), 255);
        font_draw_left(&mut c, FontFace::Regular, 44.0, Rect::new(0, 0, 700, 80), "Hamburg 12 aeiou", 0);
        let line = c.px.to_vec();
        canvas_free(&mut c);
        (ui_theme(), font_look(), UiTheme::ALL.map(font_theme_family).to_vec(), font_own(), line)
    }

    /// Atkinson's bytes as a font of the owner's own.
    fn owners_font() -> OwnFont {
        use crate::fontcheck::*;
        use std::rc::Rc;
        let atk = font_family_find(b"atkinson").unwrap();
        let file = |bold: bool| {
            let data = Rc::new(font_family_file(atk, bold).unwrap().to_vec());
            let mut facts = facts_in_process(&data).unwrap();
            facts.scale_pm = 1000;
            SafeFace::new(data, Rc::new(facts), false).unwrap()
        };
        OwnFont { regular: file(false), bold: Some(file(true)) }
    }

    /// No theme has a font chosen, and none of the owner's own is there.
    fn nothing_chosen() {
        font_set_own(None);
        font_set_sample(None);
        for t in UiTheme::ALL {
            font_set_theme_family(t, THEME_FONTS[t as usize].default);
        }
    }

    /// The kit's FONT (docs/KIT.md), by which a package sizes and lays out its text.
    fn kit_font() -> i32 {
        crate::kithost::kit_metric(33, (0, 0), 0)
    }

    // A drawing in a given theme is the one that theme makes set in the usual way with no font chosen, whatever is in
    // use, and FONT answers for the faces it is drawn in; and what was in use is in use after it, one inside another,
    // and after a panic in it.
    #[test]
    fn a_drawing_in_a_given_theme_leaves_the_one_in_use_alone() {
        ui_init(300.0);
        assert_eq!(font_init(), 0);
        nothing_chosen();
        let usual = UiTheme::ALL.map(|t| {
            ui_set_theme(t);
            drawing()
        });
        assert!(usual[0] != usual[1], "the drawing shows which theme it is in");
        let fonts = UiTheme::ALL.map(|t| {
            ui_set_theme(t);
            kit_font()
        });

        let all = |at: &str| {
            let before = in_use();
            for t in UiTheme::ALL {
                assert!(ui_in_theme(t, drawing) == usual[t as usize], "{at}: {t:?} as it is set the usual way");
                assert!(in_use() == before, "{at}: in use after {t:?}");
                assert_eq!(ui_in_theme(t, kit_font), fonts[t as usize], "{at}: FONT in {t:?}");
                // one inside another, and the outer one goes on in its own
                let (a, b, c) = ui_in_theme(t, || (drawing(), ui_in_theme(t.next(), || (drawing(), ui_theme(), font_look())), drawing()));
                assert!(a == usual[t as usize] && c == a, "{at}: around another");
                assert!(b.0 == usual[t.next() as usize] && b.1 == t.next(), "{at}: inside another");
                assert!(in_use() == before, "{at}: in use after two");
                // a family set in it goes with it
                ui_in_theme(t, || font_set_theme_family(t.next(), Some(1)));
                assert!(in_use() == before, "{at}: a family set in it");
                // a panic in the inner one, seen first by the outer one's drawing
                // (resume_unwind: a panic with no message printed)
                let r = catch_unwind(AssertUnwindSafe(|| {
                    ui_in_theme(t, || {
                        let r = catch_unwind(AssertUnwindSafe(|| {
                            ui_in_theme(t.next(), || {
                                drawing();
                                resume_unwind(Box::new(1))
                            })
                        }));
                        assert!(r.is_err() && drawing() == usual[t as usize], "{at}: after a panic inside another");
                        font_with_family(2, || resume_unwind(Box::new(2)))
                    })
                }));
                assert_eq!(r.unwrap_err().downcast_ref::<i32>(), Some(&2), "{at}: the panic goes on");
                assert!(in_use() == before, "{at}: in use after a panic");
            }
        };

        for t in UiTheme::ALL {
            ui_set_theme(t);
            all("no font chosen");
            for family in 0..FONT_FAMILIES.len() {
                font_set_theme_family(t, Some(family));
                all(FONT_FAMILIES[family].id);
            }
            // a font of the owner's own in use, over the family chosen before it
            font_set_own(Some(owners_font()));
            assert!(font_look() > FONT_FAMILIES.len() && kit_font() == 4);
            all("an owner's font");
            // with the Font sheet's sample beside it, also from within a run in the sample or in a family
            font_set_sample(Some(owners_font()));
            all("a sample beside it");
            font_with_own(true, || all("in the sample"));
            font_with_choice(None, || all("the owner's font set aside"));
            // the other theme in use while the font stays this one's
            ui_set_theme(t.next());
            assert!(font_own() && kit_font() == fonts[t.next() as usize]);
            all("another theme's owner's font");
            ui_set_theme(t);
            nothing_chosen();
        }
        ui_set_theme(UiTheme::Gothic);
    }

    // A drawing in a given look is the one a device makes that has this theme, this font and this density set in the usual
    // way, whatever is in use; a family it does not have is the theme's own; and what was in use is in use after it, one
    // inside another, and after a panic in it.
    #[test]
    fn a_drawing_in_a_given_look_leaves_the_one_in_use_alone() {
        ui_init(300.0);
        assert_eq!(font_init(), 0);
        nothing_chosen();
        // (every theme, its own font and one of another, at a page's density and at one that rounds)
        let looks = UiTheme::ALL.iter().flat_map(|&t| [None, Some(1)].into_iter().flat_map(move |f| [300.0, 212.0].map(|dpi| (t, f, dpi)))).collect::<Vec<_>>();
        let usual = looks.iter().map(|&(t, f, dpi)| {
            nothing_chosen();
            if f.is_some() {
                font_set_theme_family(t, f);
            }
            ui_init(dpi);
            ui_set_theme(t);
            drawing()
        });
        let usual = usual.collect::<Vec<_>>();
        nothing_chosen();
        assert!(usual[0] != usual[1], "the drawing shows its density");
        assert!(usual[4] != usual[6], "and its font");

        let state = || (in_use(), ui_dpi(), ui_px(1000.0), ui_text_size());
        for (t, family, dpi) in [(UiTheme::Retro, None, 300.0), (UiTheme::Classic, Some(2), 227.0), (UiTheme::Gothic, Some(4), 331.0)] {
            nothing_chosen();
            ui_init(dpi);
            ui_set_theme(t);
            if family.is_some() {
                font_set_theme_family(t, family);
            }
            let before = state();
            for (k, &(lt, lf, ld)) in looks.iter().enumerate() {
                assert!(ui_in_look(lt, lf, ld, drawing) == usual[k], "{:?} over {t:?}", looks[k]);
                assert!(state() == before, "in use after {:?}", looks[k]);
                if lf.is_none() {
                    // a font this device lacks
                    assert!(ui_in_look(lt, Some(FONT_FAMILIES.len()), ld, drawing) == usual[k], "{:?}", looks[k]);
                    assert!(ui_in_look(lt, Some(usize::MAX), ld, ui_theme) == lt);
                }
                // another inside it, which panics, and the outer one goes on in its own
                let (nt, nf, nd) = looks[(k + 5) % looks.len()];
                let r = catch_unwind(AssertUnwindSafe(|| {
                    ui_in_look(lt, lf, ld, || {
                        let r = catch_unwind(AssertUnwindSafe(|| {
                            ui_in_look(nt, nf, nd, || {
                                assert!(drawing() == usual[(k + 5) % looks.len()]);
                                resume_unwind(Box::new(1))
                            })
                        }));
                        assert!(r.is_err() && drawing() == usual[k], "{:?}: after a panic inside another", looks[k]);
                        // a theme's look keeps the density it is used at
                        assert_eq!(ui_in_theme(nt, ui_dpi), ld);
                        resume_unwind(Box::new(2))
                    })
                }));
                assert_eq!(r.unwrap_err().downcast_ref::<i32>(), Some(&2), "the panic goes on");
                assert!(state() == before, "in use after a panic in {:?}", looks[k]);
            }
        }
        ui_init(300.0);
        nothing_chosen();
        ui_set_theme(UiTheme::Gothic);
    }

    // The profile page's two sizes: no text of it is under the small size, a caption is no larger than the text, and in a
    // pixel face each is a whole step that stays where it is a pixel or two away, so no rounding moves it to another.
    #[test]
    fn the_pages_text_sizes_are_whole_steps() {
        ui_init(300.0);
        assert_eq!(font_init(), 0);
        nothing_chosen();
        for t in UiTheme::ALL {
            ui_in_theme(t, || {
                let (body, caption) = (spec().page_body, spec().page_caption);
                assert!(caption >= ui_small_size() && body >= caption && body <= ui_text_size(), "{t:?}");
                for px in [body, caption] {
                    let w = |px: f32| font_measure(FontFace::Regular, px, "Hamburg 12 aeiou");
                    assert!(w(px) > 0);
                    if spec().grays == Grays::Cut || spec().share_type == ShareType::Pixel {
                        assert!([-1.0, 1.0].iter().all(|d| w(px + d) == w(px)), "{t:?} at {px}");
                    }
                }
            });
        }
    }

    // With the fonts up and no settings read yet, each theme draws as it does with nothing chosen (THEME_FONTS).
    #[test]
    fn each_theme_starts_in_its_own_font() {
        // (a thread of its own: the fonts' state is each thread's)
        std::thread::spawn(|| {
            ui_init(300.0);
            assert_eq!(font_init(), 0);
            for t in UiTheme::ALL {
                assert_eq!(font_theme_family(t), THEME_FONTS[t as usize].default, "{t:?}");
                ui_set_theme(t);
                assert_eq!(kit_font(), ui_in_theme(t, kit_font), "{t:?}");
            }
        })
        .join()
        .unwrap();
    }

    // The themes' numbers, names and order: settings.ini has the names, packages the kit's numbers.
    #[test]
    fn each_theme_has_a_number_and_names_of_its_own() {
        assert_eq!((UiTheme::Gothic as i32, UiTheme::Classic as i32, UiTheme::Retro as i32), (0, 1, 2));
        assert_eq!(UiTheme::ALL.map(|t| t.spec().id), ["gothic", "classic", "retro"]);
        assert_eq!(UiTheme::ALL.map(|t| t.spec().kit_number), [0, 1, 2]);
        for (i, t) in UiTheme::ALL.into_iter().enumerate() {
            assert_eq!(UiTheme::from_index(i as i32), t);
            assert_eq!(UiTheme::from_id(t.spec().id.as_bytes()), Some(t));
            for o in UiTheme::ALL {
                let (a, b) = (t.spec(), o.spec());
                assert!(t == o || a.id != b.id && a.kit_number != b.kit_number && a.style_row != b.style_row);
            }
        }
        for i in [-1, UiTheme::COUNT as i32, i32::MAX, i32::MIN] {
            assert_eq!(UiTheme::from_index(i), UiTheme::Gothic, "{i}");
        }
        assert_eq!((UiTheme::from_id(b""), UiTheme::from_id(b"Gothic"), UiTheme::from_id(b"neon")), (None, None, None));
        // the next one, and round again: every theme once
        assert_eq!(UiTheme::ALL.map(UiTheme::next), [UiTheme::Classic, UiTheme::Retro, UiTheme::Gothic]);
        let mut seen = vec![UiTheme::default()];
        while seen.last().unwrap().next() != seen[0] {
            seen.push(seen.last().unwrap().next());
        }
        assert_eq!(seen, UiTheme::ALL);
    }

    // A row's measures: a corner is no deeper than half of the smallest thing it is a corner of, and what stands in a
    // sheet is clear of its corners.
    #[test]
    fn a_rows_measures_are_in_range() {
        ui_init(300.0);
        let was = ui_theme();
        for theme in UiTheme::ALL {
            ui_set_theme(theme);
            let t = spec();
            // (cut corners go a quarter deeper, ui_frame_corner)
            let fits = |what: &str, corner: i32, side: i32| assert!(corner >= 0 && ui_frame_corner(corner) <= side / 2, "{theme:?}: {what} {corner} of {side} px");
            let px = |v: f32| v as i32;
            fits("a button's", px(t.button_corner), gui_row_min_h());
            fits("a card's", px(t.card_corner), gui_row_min_h());
            fits("a surface's", px(t.surface_corner), gui_top_button_h());
            fits("a map tag's", px(t.name_tag_corner), 56);
            fits("the battery's", t.battery_corner, 34);
            fits("a chip's", gui_ends(t.chip_ends, gui_chip_h()), gui_chip_h() * 5 / 4);
            fits("a field's", gui_ends(t.field_ends, gui_field_h()), gui_field_h() * 5 / 4);
            fits("a select's", gui_ends(t.select_ends, gui_select_h()), gui_select_h() * 5 / 4);
            fits("a tag's", gui_ends(t.tag_ends, 52), 52 * 5 / 4);
            fits("the + button's", px(t.fab_corner), gui_button_h());
            fits("a popup row's", px(t.popup_row_corner), 84);
            fits("a slide-up row's", px(t.slide_row_corner), gui_row_min_h());
            fits("a tooltip's", px(t.tooltip_corner), 70);

            // a sheet: its title band is higher than the title, and what it holds stands clear of its corners
            assert!(t.sheet_title_h > ui_title_size() && t.sheet_corner <= t.sheet_title_h / 2.0, "{theme:?}");
            assert!(t.sheet_corner <= t.sheet_inset && t.sheet_corner <= t.sheet_bare_inset, "{theme:?}");
            let button = t.sheet_title_h - 2.0 * t.sheet_button_top;
            assert!((80.0..=t.sheet_title_h).contains(&button) && t.sheet_button_side >= t.sheet_button_top, "{theme:?}: a button {button} px high in it");

            // the label under an icon, a toast's text, a page's rules
            assert!((0.0..=12.0).contains(&t.button_label_lift) && (20.0..=80.0).contains(&t.toast_inset), "{theme:?}");
            assert!((2.0..=8.0).contains(&t.page_rule), "{theme:?}: a rule the panel shows");
            assert!(t.field_outline <= 160, "{theme:?}: an outline that shows on white");
            // a page's title is at least a sheet's, a slide-up sheet's no larger than one
            assert!((1.0..=2.0).contains(&t.page_title) && (0.5..=1.0).contains(&t.slide_title), "{theme:?}");
        }
        ui_set_theme(was);
    }
}
