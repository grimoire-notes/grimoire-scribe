//! ui.h: e-ink widgets. Stateless draw functions + hit tests; screens own the state.
//! Style: white surfaces, 3 px black outlines, themed corners (ui_frame) or relief (ui_box), bold labels, no grays
//! below 128 except ink, so everything stays crisp under GL16/DU refresh. A gray of the chrome is ui_gray's to give:
//! a theme may have none.
//! Sizes scale with dpi via ui_px(); at 300 dpi a standard touch target is ~ 10 mm.
//! Icons come from Terminess Nerd Font (its Material Design glyphs), or in a theme drawn in whole pixels from
//! pixelicons.rs; type follows the theme.
//! Text goes through i18n.h's _() and friends (included here for every screen).

use crate::pixelicons::{pixel_icon, pixel_icon_hollow, pixel_picture, PIXEL_CARD, PIXEL_SHAPES, PIXEL_SHAPES_OFF};
use crate::prelude::*;
use crate::relief::*;
use crate::theme::{Checkbox, Corners, Edge, Grays, Ground, HairRule, Icons, LabelFit, LightEdge, Mono, Relief, RowShape, Rule, Shade, SheetTitle, SliderShape, Strokes};
use std::cell::Cell;

// ui.c: widgets, in the theme in use: each asks its row (theme.rs, spec) for the shape and the measures it
// decides, and every shape is drawn here. Classic: Terminess, rounded corners. Gothic: book and
// blackletter type, cut-stone corners, double rules, lozenges and pointed arches. Retro: pixel type and icons, square
// panels in whole units (relief.rs).

thread_local! {
    static G_SCALE: Cell<f32> = const { Cell::new(1.0) };
    /// the density the scale is of (`ui_dpi`)
    static G_DPI: Cell<f32> = const { Cell::new(300.0) };
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconKind {
    #[default]
    None = 0,  // ICON_NONE
    Pencil = 1,  // ICON_PENCIL
    MechPencil = 2,  // ICON_MECH_PENCIL
    Ballpoint = 3,  // ICON_BALLPOINT
    Eraser = 4,  // ICON_ERASER
    Undo = 5,  // ICON_UNDO
    Redo = 6,  // ICON_REDO
    Prev = 7,  // ICON_PREV
    Next = 8,  // ICON_NEXT
    Plus = 9,  // ICON_PLUS
    Minus = 10,  // ICON_MINUS
    Close = 11,  // ICON_CLOSE
    Paper = 12,  // ICON_PAPER
    Gear = 13,  // ICON_GEAR
    Library = 14,  // ICON_LIBRARY
    Collapse = 15,  // ICON_COLLAPSE
    Expand = 16,  // ICON_EXPAND
    Grip = 17,  // ICON_GRIP
    Folder = 18,  // ICON_FOLDER
    Notebook = 19,  // ICON_NOTEBOOK
    More = 20,  // ICON_MORE
    Share = 21,  // ICON_SHARE
    Trash = 22,  // ICON_TRASH
    Check = 23,  // ICON_CHECK
    Back = 24,  // ICON_BACK
    Target = 25,  // ICON_TARGET
    Exit = 26,  // ICON_EXIT
    Tune = 27,  // ICON_TUNE
    Rename = 28,  // ICON_RENAME
    FolderMove = 29,  // ICON_FOLDER_MOVE
    FolderPlus = 30,  // ICON_FOLDER_PLUS
    Download = 31,  // ICON_DOWNLOAD
    Highlighter = 32,  // ICON_HIGHLIGHTER
    Broom = 33,  // ICON_BROOM
    Brightness = 34,  // ICON_BRIGHTNESS
    Invert = 35,  // ICON_INVERT
    Fountain = 36,  // ICON_FOUNTAIN
    InkPen = 37,  // ICON_INK_PEN (ICON_FINELINER through 2.2)
    Marker = 38,  // ICON_MARKER
    Up = 39,  // ICON_UP
    Down = 40,  // ICON_DOWN
    Music = 41,  // ICON_MUSIC
    Castle = 42,  // ICON_CASTLE
    Charcoal = 43,  // ICON_CHARCOAL
    Calligraphy = 44,  // ICON_CALLIGRAPHY
    Language = 45,  // ICON_LANGUAGE
    Pin = 46,  // ICON_PIN
    Grid = 47,  // ICON_GRID
    Copy = 48,  // ICON_COPY
    Link = 49,  // ICON_LINK
    Live = 50,  // ICON_LIVE
    Gamepad = 51,  // ICON_GAMEPAD
    Update = 52,  // ICON_UPDATE
    /// the clock and battery corner's (status.rs; not in the C tree)
    Clock = 53,
    /// the Index's (Rust only): Go to page or name, and the link areas' eye
    Search = 54,
    Eye = 55,
    /// the Links bar's New link and Index buttons (Rust only)
    LinkPlus = 56,
    Bubbles = 57,
/// Recorded touch gestures in Settings (Rust only).
    Gestures = 58,
    /// Select mode's lasso (Rust only)
    Lasso = 59,
    /// a page tile whose preview is being made (Rust only: ui_tile_loading)
    Hourglass = 60,
    /// Settings' Font chip, in Classic (2.1, Rust only)
    Font = 61,
    /// The record card's Disable (2.1, Rust only)
    Ban = 62,
    /// Files (2.2, Rust only, browser.rs): its card in the Library and All storage; a picture, a PDF and any other
    /// file; a link that is not followed; Sort; an open folder (the Go to sheet); Home (the `home` action)
    Files = 63,
    Image = 64,
    Pdf = 65,
    FileOther = 66,
    LinkOff = 67,
    Sort = 68,
    FolderOpen = 69,
    Home = 70,
    /// A calculator icon a widget package may name (2.2, Rust only)
    Calculator = 71,
    /// A widget package, and Settings' Packages category (2.2, Rust only)
    Package = 72,
    /// The home's app row and Apps page (2.3, issue #209): Calendar and Agenda (apps still to come),
    /// Browser (Files), and the status bar's Wi-Fi and Bluetooth. (The bar's battery is no icon: it is
    /// drawn, globalui.rs gui_battery, and the bundled Terminess has no battery glyph. A kind that names
    /// a glyph the fonts lack draws nothing: assets/terminess-keep.txt, rust/tests/test_terminess_keep.rs.)
    Calendar = 73,
    Agenda = 74,
    Browser = 75,
    Wifi = 76,
    Bluetooth = 77,
    Keyboard = 78,
    /// The Spray tool (2.4, Rust only, issue #388)
    Spray = 79,
    /// The Shader tool (2.4, Rust only, issue #400)
    Shader = 80,
}
impl IconKind {
    /// ICON_COUNT
    pub const COUNT: usize = 81;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UiMetrics {
    pub dpi: f32,
    /// dpi / 300
    pub scale: f32,
}

/// A box in the theme's shape (rounded, cut corners or square), same arguments as canvas_round_rect. A white box with
/// a line round it is `ui_box`, which a theme may lift off the page; this is its flat shape.
pub fn ui_frame(c: &mut Canvas, r: Rect, radius: i32, gray: u8, filled: bool, t: i32) {
    ui_frame_exact(c, r, ui_frame_corner(radius), gray, filled, t);
}

/// How deep ui_frame's corners go for a radius: cut corners a quarter deeper than round ones, to look as large.
pub fn ui_frame_corner(radius: i32) -> i32 {
    match spec().corners {
        Corners::Cut => radius + radius / 4,
        Corners::Round => radius,
        Corners::Square => 0,
    }
}

/// ui_frame with its corners `corner` deep, cut or round: a sheet, a toast, the line inside a carved panel.
pub fn ui_frame_exact(c: &mut Canvas, r: Rect, corner: i32, gray: u8, filled: bool, t: i32) {
    frame(c, r, corner, ui_gray(gray), filled, t);
}

/// ui_frame in a gray that is not the chrome's: a package's own, drawn as it asks for it in every theme.
pub fn ui_frame_own_gray(c: &mut Canvas, r: Rect, radius: i32, gray: u8, filled: bool, t: i32) {
    frame(c, r, ui_frame_corner(radius), gray, filled, t);
}

fn frame(c: &mut Canvas, r: Rect, corner: i32, gray: u8, filled: bool, t: i32) {
    match spec().corners {
        Corners::Cut => canvas_chamfer_rect(c, r, corner, gray, filled, t),
        Corners::Round => canvas_round_rect(c, r, corner, gray, filled, t),
        Corners::Square if filled => canvas_fill(c, r, gray),
        Corners::Square => canvas_rect_outline(c, r, ui_units(t), gray),
    }
}

/// ui_frame's shape turned inside out: `gray` over the part of r outside the shape ui_frame fills there (Gothic's
/// cut corners, Classic's round ones; a square box has none). A Library card paints its paper back over its picture's
/// corners with it, so nothing of the picture shows past its frame (#332).
pub fn ui_frame_outside(c: &mut Canvas, r: Rect, radius: i32, gray: u8) {
    let corner = ui_frame_corner(radius);
    match spec().corners {
        Corners::Cut => canvas_chamfer_rect_outside(c, r, corner, gray),
        Corners::Round => canvas_round_rect_outside(c, r, corner, gray),
        Corners::Square => {}
    }
}

// ---- boxes: what a theme with relief (theme.rs, Relief) lifts off the page or sets into it ----

/// A white box with a line t wide round it, in the theme's shape: a card, a row, a button. A theme with relief lifts it
/// off the page inside r: a line of 5 px and more is two units there, one of 7 and more (the picked one of a set) a
/// plain frame of three, and a gray one is a control that does nothing now, whose outline is dots.
pub fn ui_box(c: &mut Canvas, r: Rect, radius: i32, gray: u8, t: i32) {
    match spec().relief {
        Relief::Flat => flat_box(c, r, radius, gray, t),
        Relief::Bevel if gray != 0 => relief_dotted(c, r),
        Relief::Bevel if t >= ui_px(7.0) => relief_knob(c, r, 3, 0),
        Relief::Bevel => relief_raised(c, r, if t >= ui_px(5.0) { 2 } else { 1 }, 2, spec().light_edge),
    }
}

/// The white plate an icon stands on in a line of a list, in a line t wide: a box, but a line alone where the list has no
/// boxes of its own (theme.rs, RowShape::Ruled): it is no button.
pub fn ui_icon_plate(c: &mut Canvas, r: Rect, radius: i32, t: i32) {
    match spec().rows {
        RowShape::Card => ui_box(c, r, radius, 0, t),
        RowShape::Ruled => flat_box(c, r, radius, 0, ui_unit()),
    }
}

/// A box that stands over a screen: a popup, a held thing's card, the editor's toolbar. As `ui_box`, with one line
/// round it in a theme with relief however thick `t` is.
pub fn ui_panel(c: &mut Canvas, r: Rect, radius: i32, t: i32) {
    match spec().relief {
        Relief::Flat => flat_box(c, r, radius, 0, t),
        Relief::Bevel => relief_raised(c, r, 1, 2, spec().light_edge),
    }
}

/// The same for a panel whose controls stand near its edges (the selection's bar, a widget's window), and so with no dots
/// inside it.
pub fn ui_panel_bare(c: &mut Canvas, r: Rect, radius: i32, t: i32) {
    match spec().relief {
        Relief::Flat => flat_box(c, r, radius, 0, t),
        Relief::Bevel => relief_raised(c, r, 1, 2, LightEdge::Bare),
    }
}

/// The bar of controls r at a screen's foot, one line t wide round it, or in a theme with relief white with a groove over
/// it, from the end of the gap above: the controls in it have edges enough.
pub fn ui_foot_bar(c: &mut Canvas, r: Rect, radius: i32, t: i32) {
    match spec().relief {
        Relief::Flat => flat_box(c, r, radius, 0, t),
        Relief::Bevel => {
            canvas_fill(c, r, 255);
            relief_groove(c, r.x, r.x + r.w, r.y - 2 * ui_unit());
        }
    }
}

/// A white box that holds something: a field, a value, a list inside a sheet. As `ui_box`, but a theme with relief sets
/// it into the page.
pub fn ui_well(c: &mut Canvas, r: Rect, radius: i32, gray: u8, t: i32) {
    match spec().relief {
        Relief::Flat => flat_box(c, r, radius, gray, t),
        Relief::Bevel => relief_well(c, r, 2, spec().light_edge, 255),
    }
}

/// A box to tick, empty or filled black (its check is the caller's, white): white in a line t wide, or in a theme with
/// relief set into the page.
pub fn ui_tick_box(c: &mut Canvas, r: Rect, radius: i32, on: bool, t: i32) {
    let face = if on { 0 } else { 255 };
    match spec().relief {
        Relief::Flat => {
            ui_frame(c, r, radius, face, true, 0);
            ui_frame(c, r, radius, 0, false, t);
        }
        Relief::Bevel => relief_well(c, r, 2, spec().light_edge, face),
    }
}

/// The line round a picture that is drawn already (a cover, a preview, a tile): over its edge, inside r. One of 5 px and
/// more, the picked one of a set, is the plain frame in every theme.
pub fn ui_picture_frame(c: &mut Canvas, r: Rect, radius: i32, gray: u8, t: i32) {
    ui_frame(c, r, radius, gray, false, t);
    match spec().relief {
        Relief::Bevel if t < ui_px(5.0) => {
            // (a well's edges: the heavy one a unit, so that the picture keeps its room, and the dots inside the others
            // on two units of white, so that they read on a dark picture too)
            let (u, ink) = (ui_unit(), ui_gray(gray));
            canvas_fill(c, Rect::new(r.x + u, r.y + u, r.w - 2 * u, u), ink);
            canvas_fill(c, Rect::new(r.x + u, r.y + u, u, r.h - 2 * u), ink);
            if spec().light_edge == LightEdge::Dotted && relief_fits(r) {
                canvas_fill(c, Rect::new(r.x + 2 * u, r.y + r.h - 3 * u, r.w - 3 * u, 2 * u), 255);
                canvas_fill(c, Rect::new(r.x + r.w - 3 * u, r.y + 2 * u, 2 * u, r.h - 3 * u), 255);
                let (x1, y1) = (r.x + r.w - 2 * u, r.y + r.h - 2 * u);
                dots_across(c, dots_back(r.x + 3 * u, x1), x1, y1 - u, ink);
                dots_down(c, x1 - u, dots_back(r.y + 3 * u, y1), y1, ink);
            }
        }
        Relief::Flat | Relief::Bevel => {}
    }
}

/// The mark of a picture r that is ticked among others, over its frame: a second line inside it, or in a theme with relief
/// a plain frame of three units with two of white inside it, and a check on black in the corner.
pub fn ui_picture_ticked(c: &mut Canvas, r: Rect) {
    match spec().relief {
        Relief::Flat => ui_frame(c, rect_inflate(r, -ui_px(7.0)), 0, 0, false, ui_px(4.0)),
        Relief::Bevel => {
            let u = ui_unit();
            canvas_rect_outline(c, rect_inflate(r, -3 * u), 2 * u, 255);
            canvas_rect_outline(c, r, 3 * u, 0);
            let side = (17 * u).min(r.w / 2).min(r.h / 2);
            let mark = Rect::new(r.x + r.w - side, r.y, side, side);
            canvas_fill(c, Rect::new(mark.x - 2 * u, mark.y, mark.w + 2 * u, mark.h + 2 * u), 255);
            canvas_fill(c, mark, 0);
            ui_icon(c, IconKind::Check, rect_inflate(mark, -2 * u), 255);
            canvas_rect_outline(c, r, 3 * u, 0);
        }
    }
}

/// The caption r of a picture, the picked one of a set or not, before its text is drawn, and the ink of that: in a theme
/// with relief the picked one's is a black bar under its frame, white on it.
pub fn ui_caption(c: &mut Canvas, r: Rect, picked: bool, gray: u8) -> u8 {
    match spec().relief {
        Relief::Bevel if picked => {
            canvas_fill(c, r, 0);
            255
        }
        Relief::Flat | Relief::Bevel => ui_gray(gray),
    }
}

/// The tray a screen's floating controls lie in, the editor's toolbar: a white box in a line t wide, or in a theme with
/// a desk a piece of the desk, with the controls raised on it. There a side on the screen's own edge has no line and the
/// one across from it, which is to the page, is two units wide; where no side is on an edge the right and the bottom are,
/// as they are of anything raised. Its first `head` px are white in every theme, over a line: what stands there has no
/// box of its own. Returns what is inside its edge.
pub fn ui_tray(c: &mut Canvas, r: Rect, radius: i32, t: i32, head: i32) -> Rect {
    match spec().relief {
        Relief::Flat => {
            flat_box(c, r, radius, 0, t);
            r
        }
        Relief::Bevel => {
            let u = ui_unit();
            let (left, top, right, foot) = (r.x <= 0, r.y <= 0, r.x + r.w >= c.w, r.y + r.h >= c.h);
            let side = |on_edge: bool, heavy: bool| if on_edge { 0 } else if heavy { 2 * u } else { u };
            let (x0, y0) = (r.x + side(left, right), r.y + side(top, foot));
            let (x1, y1) = (r.x + r.w - side(right, true), r.y + r.h - side(foot, true));
            let inside = Rect::new(x0, y0, x1 - x0, y1 - y0);
            let head = (r.y + head - y0).clamp(0, inside.h);
            canvas_fill(c, r, 0);
            canvas_fill(c, Rect { h: head, ..inside }, 255);
            relief_desk_in(c, Rect { y: y0 + head + u, h: (inside.h - head - u).max(0), ..inside });
            inside
        }
    }
}

fn flat_box(c: &mut Canvas, r: Rect, radius: i32, gray: u8, t: i32) {
    ui_frame(c, r, radius, 255, true, 0);
    ui_frame(c, r, radius, gray, false, t);
}

/// A sheet from side to side of the screen that comes down from the status bar, the quick settings: white over a line t
/// px wide, or a raised panel.
pub fn ui_drawer(c: &mut Canvas, r: Rect, t: i32) {
    match spec().relief {
        Relief::Flat => {
            canvas_fill(c, r, 255);
            canvas_fill(c, Rect::new(r.x, r.y + r.h - t, r.w, t), 0);
        }
        Relief::Bevel => {
            // (from the first whole unit of the screen on: a panel under the status bar has its line up to there)
            let y = -(-r.y).div_euclid(ui_unit()) * ui_unit();
            relief_raised(c, Rect::new(r.x, y, r.w, r.y + r.h - y), 1, 3, spec().light_edge);
        }
    }
}

/// The place r of a control on the ground `inside` (a tray's inside, or the screen), once it is drawn, `gap` px from the
/// next of its group: on a desk white round it.
pub fn ui_seat(c: &mut Canvas, inside: Rect, r: Rect, gap: i32) {
    match spec().ground {
        Ground::Paper => {}
        Ground::Dots => {
            let clip = c.clip;
            c.clip = rect_intersect(clip, inside);
            relief_seat(c, r, gap);
            c.clip = clip;
        }
    }
}

/// What parts two groups of a tray's controls, in `space`, the place between the two: a light line at y, or on a desk
/// white from side to side of the column (`inside`), with a groove across its middle, or the groove's line alone where there
/// is no room for the groove.
pub fn ui_tray_break(c: &mut Canvas, inside: Rect, space: Rect, y: i32, t: i32, gray: u8) {
    match spec().ground {
        Ground::Paper => ui_divider(c, space.x, space.x + space.w, y, t, gray),
        Ground::Dots => {
            canvas_fill(c, Rect::new(inside.x, space.y, inside.w, space.h), 255);
            let (u, x1) = (ui_unit(), space.x + space.w);
            if space.h >= relief_groove_h() + 2 * u {
                relief_groove(c, space.x, x1, space.y + (space.h - relief_groove_h()) / 2);
            } else {
                canvas_fill(c, Rect::new(space.x, space.y + (space.h - u) / 2, space.w, u), 0);
            }
        }
    }
}

/// The well among a tray's buttons that says a value, `out` px wider than they are on each side: on a desk as wide as
/// they are, and shallow, so that the value has the room. Returns the box it drew.
pub fn ui_tray_well(c: &mut Canvas, r: Rect, out: i32, radius: i32, gray: u8, t: i32) -> Rect {
    match spec().ground {
        Ground::Paper => {
            ui_well(c, r, radius, gray, t);
            r
        }
        Ground::Dots => {
            let at = Rect::new(r.x + out, r.y, r.w - 2 * out, r.h);
            relief_well(c, at, 1, LightEdge::Bare, 255);
            at
        }
    }
}
/// How wide the value in it may be.
pub fn ui_tray_well_room(w: i32, out: i32) -> i32 {
    match spec().ground {
        Ground::Paper => w,
        Ground::Dots => w - 2 * out - 4 * ui_unit(),
    }
}

/// The box of a button at the screen's foot, of the place r it is tapped in: in a theme with relief it ends where a
/// keyboard docked there ends (keyboard.rs), so that none of its heavy edge shows under the keys.
pub fn ui_foot_box(r: Rect, screen_h: i32) -> Rect {
    match spec().relief {
        Relief::Flat => r,
        Relief::Bevel => Rect { h: r.h.min(screen_h - crate::keyboard::keyboard_foot() - r.y), ..r },
    }
}

/// A control r inside the raised box `within`, less what the box's edge takes there: r itself in a theme with no relief.
/// Its place for a tap is still r.
pub fn ui_within(within: Rect, r: Rect) -> Rect {
    match spec().relief {
        Relief::Bevel if relief_fits(within) => {
            let u = ui_unit();
            rect_intersect(r, Rect::new(within.x + 3 * u, within.y + 3 * u, within.w - 7 * u, within.h - 7 * u))
        }
        Relief::Flat | Relief::Bevel => r,
    }
}

/// The place r of an icon in the raised box `within`, a unit clear of the box's edges and dots: r itself in a theme with
/// no relief, whose boxes have nothing inside their line there.
pub fn ui_icon_within(within: Rect, r: Rect) -> Rect {
    match spec().relief {
        Relief::Bevel if relief_fits(within) => {
            let u = ui_unit();
            rect_intersect(r, Rect::new(within.x + 4 * u, within.y + 4 * u, within.w - 7 * u, within.h - 7 * u))
        }
        Relief::Flat | Relief::Bevel => r,
    }
}

/// The part of a raised box (`ui_box`, `ui_button`) that what it holds is centred in: r less its heavy edge, or r in a
/// theme with none.
pub fn ui_room(r: Rect) -> Rect {
    match spec().relief {
        Relief::Bevel if relief_fits(r) => Rect::new(r.x, r.y, r.w - 2 * ui_unit(), r.h - 2 * ui_unit()),
        Relief::Flat | Relief::Bevel => r,
    }
}
/// How wide a raised box h high is whose room is w wide: a box made to the width of the text in it.
pub fn ui_box_w(w: i32, h: i32) -> i32 {
    let any = Rect::new(0, 0, w.max(h), h);
    w + any.w - ui_room(any).w
}
/// The same for text at a raised box's left, pad px in from its sides and past the dots where it has them.
pub fn ui_text_room(r: Rect, pad: i32) -> Rect {
    let lead = match spec().light_edge {
        LightEdge::Dotted if relief_fits(r) => 3 * ui_unit(),
        LightEdge::Bare | LightEdge::Dotted => 0,
    };
    let room = rect_inflate(ui_room(r), -pad);
    Rect::new(room.x + lead, room.y, room.w - 2 * lead, room.h)
}
/// The same as `ui_room` of a well (`ui_well`).
pub fn ui_well_room(r: Rect) -> Rect {
    match spec().relief {
        Relief::Bevel if relief_fits(r) => {
            Rect::new(r.x + 2 * ui_unit(), r.y + 2 * ui_unit(), r.w - 2 * ui_unit(), r.h - 2 * ui_unit())
        }
        Relief::Flat | Relief::Bevel => r,
    }
}

/// The frame round what a keyboard or a controller has its place on: r is the thing itself, and the frame stands
/// round it, three units wide past a white gap of two in a theme with relief, t px wide at its edge otherwise.
pub fn ui_focus_frame(c: &mut Canvas, r: Rect, radius: i32, t: i32) {
    match spec().relief {
        Relief::Flat => ui_frame(c, r, radius, 0, false, t),
        Relief::Bevel => {
            let u = ui_unit();
            canvas_rect_outline(c, rect_inflate(r, 2 * u), 2 * u, 255);
            canvas_rect_outline(c, rect_inflate(r, 5 * u), 3 * u, 0);
        }
    }
}

// ---- lines and marks ----

/// The width of a line of the chrome t px wide: itself, or whole units where a box is square.
pub fn ui_stroke(t: i32) -> i32 {
    match spec().corners {
        Corners::Cut | Corners::Round => t,
        Corners::Square => ui_units(t),
    }
}

/// A straight line of the chrome, as canvas_hline: under a header, across a panel. A light one between two groups is
/// `ui_divider`.
pub fn ui_hline(c: &mut Canvas, x0: i32, x1: i32, y: i32, t: i32, gray: u8) {
    canvas_hline(c, x0, x1, y, ui_stroke(t), ui_gray(gray));
}
/// The same down, as canvas_vline.
pub fn ui_vline(c: &mut Canvas, x: i32, y0: i32, y1: i32, t: i32, gray: u8) {
    canvas_vline(c, x, y0, y1, ui_stroke(t), ui_gray(gray));
}

/// The light line between two groups of controls or two rows, t px of `gray`; a line of dots in a theme that has no
/// grays, on a band of white of its own so that it reads on a desk too.
pub fn ui_divider(c: &mut Canvas, x0: i32, x1: i32, y: i32, t: i32, gray: u8) {
    match spec().hair_rule {
        HairRule::Gray => canvas_hline(c, x0, x1, y, t, gray),
        HairRule::Dotted => {
            let u = ui_unit();
            canvas_fill(c, Rect::new(x0, y - u, x1 - x0, 3 * u), 255);
            dots_across(c, x0, x1, y, 0);
        }
    }
}

/// The same from y0 down to y1 at x.
pub fn ui_divider_v(c: &mut Canvas, x: i32, y0: i32, y1: i32, t: i32, gray: u8) {
    match spec().hair_rule {
        HairRule::Gray => canvas_vline(c, x, y0, y1, t, gray),
        HairRule::Dotted => dots_down(c, x, y0, y1, 0),
    }
}

/// The band under a heading in a list, a tint of `gray`; white over a line of dots in a theme without grays.
pub fn ui_heading_band(c: &mut Canvas, r: Rect, gray: u8) {
    match spec().grays {
        Grays::Shown => canvas_fill(c, r, gray),
        Grays::Cut => {
            canvas_fill(c, r, 255);
            dots_across(c, r.x, r.x + r.w, r.y + r.h - ui_unit(), 0);
        }
    }
}

/// A small round mark of the chrome of radius r at (cx, cy): "more here" in a button's corner, a step of a row. Square
/// where a box is, as wide in whole units.
pub fn ui_dot(c: &mut Canvas, cx: f32, cy: f32, r: f32, gray: u8) {
    match spec().corners {
        Corners::Cut | Corners::Round => canvas_disc_aa(c, cx, cy, r, gray, 1.0),
        Corners::Square => {
            let s = ((2.0 * r / ui_unit() as f32).round() as i32).max(1) * ui_unit();
            let at = |v: f32| (v - s as f32 / 2.0).round() as i32;
            canvas_fill(c, Rect::new(at(cx), at(cy), s, s), ui_gray(gray));
        }
    }
}

/// The grip at the top of a card that a drag closes, r its bar: a gray bar, or a short groove in a theme with relief.
pub fn ui_grip(c: &mut Canvas, r: Rect) {
    match spec().relief {
        Relief::Flat => canvas_fill(c, r, 160),
        Relief::Bevel => relief_groove(c, r.x, r.x + r.w, r.y),
    }
}

/// The track of a scroll bar whose thumb is solid black, r whole: a tint of `gray`, or white between two lines in a theme
/// without grays.
pub fn ui_scroll_track(c: &mut Canvas, r: Rect, gray: u8) {
    match spec().grays {
        Grays::Shown => canvas_fill(c, r, gray),
        Grays::Cut => {
            canvas_fill(c, r, 255);
            canvas_rect_outline(c, r, ui_unit(), 0);
        }
    }
}

/// The light line round a sample on a control's white face, t px of `gray`: none in a theme without grays, where it
/// would stand beside the control's own edge.
pub fn ui_sample_edge(c: &mut Canvas, r: Rect, t: i32, gray: u8) {
    match spec().grays {
        Grays::Shown => canvas_rect_outline(c, r, t, gray),
        Grays::Cut => {}
    }
}

/// A box in dashes, as canvas_dash_rect: a link whose page is gone, a place that takes nothing, one that waits for something.
pub fn ui_dash_rect(c: &mut Canvas, r: Rect, t: i32, on: i32, off: i32, halo: i32) {
    canvas_dash_rect(c, r, ui_stroke(t), ui_stroke(on), ui_stroke(off), halo);
}

// ---- the chrome's lines at a slope, its discs and pictures ----

/// w px as whole units, one at least.
fn units(w: f32) -> i32 {
    ((w / ui_unit() as f32).round() as i32).max(1)
}

/// A line w px wide through the points: a graph's, a curve's.
pub fn ui_poly(c: &mut Canvas, pts: &[(f32, f32)], w: f32, gray: u8) {
    match spec().strokes {
        Strokes::Smooth => {
            for p in pts.windows(2) {
                canvas_line_aa(c, p[0].0, p[0].1, p[1].0, p[1].1, w, gray);
            }
        }
        Strokes::Whole => cells_poly(c, pts, units(w), None, ui_gray(gray)),
    }
}

/// The same in black dashes, t, on and off in px, as canvas_dash_poly: with `halo` px of white round them.
pub fn ui_dash_poly(c: &mut Canvas, pts: &[(f32, f32)], t: i32, on: i32, off: i32, halo: i32) {
    match spec().strokes {
        Strokes::Smooth => {
            canvas_dash_poly(c, pts, t, on, off, halo, 0);
        }
        Strokes::Whole => {
            let t = units(t as f32);
            if halo > 0 {
                cells_poly(c, pts, t + 2 * units(halo as f32), None, 255);
            }
            cells_poly(c, pts, t, Some((units(on as f32), units(off as f32))), 0);
        }
    }
}

/// A disc of radius r round (cx, cy).
pub fn ui_disc(c: &mut Canvas, cx: f32, cy: f32, r: f32, gray: u8) {
    match spec().strokes {
        Strokes::Smooth => canvas_disc_aa(c, cx, cy, r, gray, 1.0),
        Strokes::Whole => cells_disc(c, cx, cy, r, gray),
    }
}

/// A black ring of radius r and t px wide round (cx, cy), white inside.
pub fn ui_ring(c: &mut Canvas, cx: f32, cy: f32, r: f32, t: f32) {
    match spec().strokes {
        Strokes::Smooth => {
            canvas_disc_aa(c, cx, cy, r, 0, 1.0);
            if r > t {
                canvas_disc_aa(c, cx, cy, r - t, 255, 1.0);
            }
        }
        Strokes::Whole => cells_ring(c, cx, cy, r, t, 0),
    }
}

/// A graph's dot of radius r round (cx, cy): in a ring t px wide, the darker the higher its level (0 to 4, as
/// canvas_disc_pattern's), and black without a ring at the highest.
pub fn ui_graph_dot(c: &mut Canvas, cx: f32, cy: f32, r: f32, t: f32, level: i32) {
    match spec().strokes {
        Strokes::Smooth => {
            canvas_disc_pattern(c, cx, cy, r, level);
            if level < 4 {
                ui_ring(c, cx, cy, r, t);
                canvas_disc_pattern(c, cx, cy, (r - t).max(0.0), level);
            }
        }
        Strokes::Whole => cells_ring(c, cx, cy, r, t, level),
    }
}

/// A small lozenge round (cx, cy), r px from its middle to its corners.
pub fn ui_lozenge(c: &mut Canvas, cx: f32, cy: f32, r: f32, gray: u8) {
    match spec().strokes {
        Strokes::Smooth => canvas_lozenge(c, cx, cy, r, gray),
        Strokes::Whole => cells_lozenge(c, cx, cy, r, gray),
    }
}

/// How far apart the dots of a leader are, in dots.
const LEADER_PITCH: i32 = 4;

/// The dots that lead from a word to its number on one line, from x0 to x1 on the baseline `base`. One is a unit wide in
/// every theme (4 px at 300 dpi: a panel shows a dot of two as a gray speck) with three of white after it, on a grid
/// fixed to the canvas, so that the dots of one line stand under those of the line above. None that does not fit whole,
/// and none at all where there would be fewer than three: they lead nowhere.
pub fn ui_leader(c: &mut Canvas, x0: i32, x1: i32, base: i32) {
    let u = ui_unit();
    let pitch = LEADER_PITCH * u;
    let first = (x0 + pitch - 1).div_euclid(pitch) * pitch;
    if first + 2 * pitch + u > x1 {
        return;
    }
    for x in (first..=x1 - u).step_by(pitch as usize) {
        canvas_fill(c, Rect::new(x, base - u, u, u), 0);
    }
}

/// The sides of a seal and of the picture in it, in cells.
pub const SEAL_CELLS: i32 = 25;
pub const SEAL_PICTURE: usize = 13;

/// The picture in a seal, a mark that was earned: its rows, `#` for black.
pub type Seal = [&'static str; SEAL_PICTURE];

/// The side of the seal drawn in a box of `side` px: whole cells of whole pixels.
pub fn ui_seal_side(side: i32) -> i32 {
    (side / SEAL_CELLS).max(1) * SEAL_CELLS
}

/// The seal in the middle of r, its picture in a round line two cells wide, at the largest whole number of pixels a cell
/// that fits r. It is a stamp pressed on the page: black and white, the same in every theme, and always round, so that it
/// is never taken for a picture's frame. (Where a cell is a unit, at 100 px on a screen of 300 dpi, it is in whole units.)
/// What is under it stays outside its line.
pub fn ui_seal(c: &mut Canvas, r: Rect, seal: &Seal) {
    let side = ui_seal_side(r.w.min(r.h));
    let cell = side / SEAL_CELLS;
    let (x, y) = (r.x + (r.w - side) / 2, r.y + (r.h - side) / 2);
    let mid = SEAL_CELLS / 2;
    for (reach, gray) in [(mid, 0), (mid - 2, 255)] {
        for j in -reach..=reach {
            // (as relief.rs draws a disc: the cells whose middle is within half of one of its edge)
            let half = (0..=reach).rev().find(|i| 4 * (i * i + j * j) <= (2 * reach + 1) * (2 * reach + 1)).unwrap_or(0);
            canvas_fill(c, Rect::new(x + (mid - half) * cell, y + (mid + j) * cell, (2 * half + 1) * cell, cell), gray);
        }
    }
    let from = mid - SEAL_PICTURE as i32 / 2;
    for (j, row) in seal.iter().enumerate() {
        for (i, _) in row.bytes().enumerate().filter(|(_, b)| *b == b'#') {
            canvas_fill(c, Rect::new(x + (from + i as i32) * cell, y + (from + j as i32) * cell, cell, cell), 0);
        }
    }
}

/// Makes what stands in r, drawn smooth in black and white, a picture in the theme's own strokes: nothing to do where
/// they are smooth. For a picture given as outlines, a folder's.
pub fn ui_whole(c: &mut Canvas, r: Rect) {
    match spec().strokes {
        Strokes::Smooth => {}
        Strokes::Whole => cells_whole(c, r),
    }
}

// ---- the chrome's grays ----

/// The lightest gray of the chrome that a theme without grays draws black: what is lighter is a tint under something.
const TINT: u8 = 204;

/// A gray of the chrome as the theme in use draws it: itself, or in a theme without grays (theme.rs, Grays::Cut) black
/// for text, a line or an icon and white for a tint. Every gray a screen draws its own parts in goes through here; a
/// picture's (a cover, a preview, a page) does not.
pub fn ui_gray(gray: u8) -> u8 {
    match spec().grays {
        Grays::Shown => gray,
        Grays::Cut if gray < TINT => 0,
        Grays::Cut => 255,
    }
}

/// Over the text and the icon of a control that does nothing now, r the room they are in: a theme without grays draws
/// them black, and cuts them by a checker here to show it. The others drew them gray.
pub fn ui_cut(c: &mut Canvas, r: Rect) {
    match spec().grays {
        Grays::Shown => {}
        Grays::Cut => relief_cut(c, r),
    }
}

/// The same for a control that drew its own text and icon on its box r, in the state st.
pub fn ui_cut_face(c: &mut Canvas, r: Rect, st: ButtonStyle) {
    match st {
        ButtonStyle::Disabled => ui_cut(c, rect_inflate(ui_room(r), -ui_px(8.0))),
        ButtonStyle::Plain | ButtonStyle::Selected | ButtonStyle::Primary => {}
    }
}

/// Every other pixel of the dark ones in r cleared, so that what is there reads as gone (a link whose page was deleted)
/// and not as the gray of a disabled button; in a theme without grays cut as `ui_cut` does.
pub fn ui_dim(c: &mut Canvas, r: Rect) {
    match spec().grays {
        Grays::Shown => {}
        Grays::Cut => return relief_cut(c, r),
    }
    let r = rect_intersect(r, c.clip);
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let p = &mut c.px[(y * c.stride + x) as usize];
            if *p < 128 && ((x ^ y) & 1) == 1 {
                *p = 255;
            }
        }
    }
}

/// The face of the chrome's text in columns, regular or bold (theme.rs, Mono).
pub fn ui_mono(bold: bool) -> FontFace {
    match spec().mono {
        Mono::Text if font_is_even(FontFace::Regular) => {
            if bold { FontFace::Bold } else { FontFace::Regular }
        }
        Mono::Fixed | Mono::Text => {
            if bold { FontFace::FixedBold } else { FontFace::Fixed }
        }
    }
}

/// The ink of a control's text and icon in the state `st` (a disabled one's ends with `ui_cut`).
pub fn ui_ink(st: ButtonStyle) -> u8 {
    match st {
        ButtonStyle::Selected => 255,
        ButtonStyle::Disabled => ui_gray(crate::globalui::GUI_GRAY_DISABLED),
        ButtonStyle::Plain | ButtonStyle::Primary => 0,
    }
}

// ---- the ground ----

/// What the chrome lies on, over r: white, or a desk of dots in a theme that has one. A screen's own clear is
/// globalui.rs's `gui_ground`, which lays the page on it; this is the ground alone: the status bar's strip, the
/// editor's toolbar.
pub fn ui_ground(c: &mut Canvas, r: Rect) {
    match spec().ground {
        Ground::Paper => canvas_fill(c, r, 255),
        Ground::Dots => relief_desk(c, r),
    }
}

/// A pointed (equilateral) arch: springers at (x0, ys) and (x1, ys), stroked with width w.
// (3.14159265f is the C's float literal, not f32::consts::PI)
#[allow(clippy::approx_constant, clippy::excessive_precision)]
fn arch(c: &mut Canvas, x0: f32, x1: f32, ys: f32, w: f32, gray: u8) {
    let span = x1 - x0;
    const SEG: i32 = 8;
    for side in 0..2 {
        // Left half: arc centred on the right springer; right half mirrored.
        let ccx = if side == 0 { x1 } else { x0 };
        let a0 = if side == 0 { 3.14159265f32 } else { 0.0 };
        let a1 = if side == 0 { 2.0943951f32 } else { 1.0471976 };
        // (ccx + span * cosf(a0) and ys - span * sinf(a0) are contracted multiply-adds in the C build: fmla)
        let mut px = fmla(span, a0.cos(), ccx);
        let mut py = fmla(-span, a0.sin(), ys);
        for i in 1..=SEG {
            let th = a0 + (a1 - a0) * i as f32 / SEG as f32;
            let qx = fmla(span, th.cos(), ccx);
            let qy = fmla(-span, th.sin(), ys);
            canvas_line_aa(c, px, py, qx, qy, w, gray);
            px = qx;
            py = qy;
        }
    }
}

/// A cornice of pointed arches h px deep hanging from y, whatever the theme: the Library cover's (bin/mkicon.rs). No
/// screen has one.
pub fn ui_frieze(c: &mut Canvas, x0: i32, x1: i32, y: i32, h: i32, gray: u8) {
    if x1 - x0 < h {
        return;
    }
    // A cornice of pointed arches hanging from the rule at y, a lozenge drop at every springer.
    let mut span = h as f32 / 0.866;
    let n = ((x1 - x0) as f32 / span) as i32;
    if n < 1 {
        return;
    }
    span = (x1 - x0) as f32 / n as f32;
    let ys = fmla(span, 0.866, y as f32);
    let w = ui_px(3.0) as f32;
    for i in 0..n {
        arch(c, fmla(span, i as f32, x0 as f32), fmla(span, (i + 1) as f32, x0 as f32), ys, w, gray,
        );
    }
    for i in 0..=n {
        let x = fmla(span, i as f32, x0 as f32);
        canvas_line_aa(c, x, y as f32, x, ys, w, gray);
        canvas_lozenge(c, x, ys + ui_px(7.0) as f32, ui_px(7.0) as f32, gray);
    }
}

/// A horizontal rule (gothic: thick over thin; retro: a groove, which has one weight).
pub fn ui_rule(c: &mut Canvas, x0: i32, x1: i32, y: i32, t: i32, gray: u8) {
    match spec().rule {
        Rule::Single => canvas_hline(c, x0, x1, y, t, gray),
        Rule::ThickOverThin => {
            // Thick over thin, the way a printer's rule frames a title page.
            canvas_hline(c, x0, x1, y, t, gray);
            canvas_hline(c, x0, x1, y + t + ui_px(5.0), ui_px(2.0), gray);
        }
        Rule::Etched => relief_groove(c, x0, x1, y),
    }
}

/// A line t wide at y that parts a screen's controls from what is on it: under tabs, over a row of buttons. A groove, its
/// foot where the line is, in a theme whose rules are.
pub fn ui_part_rule(c: &mut Canvas, x0: i32, x1: i32, y: i32, t: i32) {
    match spec().rule {
        Rule::Single | Rule::ThickOverThin => canvas_hline(c, x0, x1, y, t, 0),
        Rule::Etched => relief_groove(c, x0, x1, y - 2 * ui_unit()),
    }
}

/// An ornamental divider centred on y: thin rule broken by a lozenge with two small ones beside it. Gothic's sheets
/// draw it under their title, and the home between its app row and its sorting line (globalui.rs
/// `gui_section_break`, #332).
pub fn ui_ornament(c: &mut Canvas, x0: i32, x1: i32, y: i32, gray: u8) {
    let mid = (x0 + x1) / 2;
    let gap = ui_px(60.0);
    canvas_hline(c, x0, mid - gap, y - ui_px(1.0), ui_px(2.0), gray);
    canvas_hline(c, mid + gap, x1, y - ui_px(1.0), ui_px(2.0), gray);
    canvas_lozenge(c, mid as f32, y as f32, ui_px(16.0) as f32, gray);
    canvas_lozenge(c, (mid - ui_px(36.0)) as f32, y as f32, ui_px(8.0) as f32, gray,
    );
    canvas_lozenge(c, (mid + ui_px(36.0)) as f32, y as f32, ui_px(8.0) as f32, gray,
    );
}

/// Gothic quatrefoil ornament of radius r.
pub fn ui_emblem(c: &mut Canvas, cx: f32, cy: f32, r: f32, ink: u8, bg: u8) {
    // Quatrefoil: four overlapping lobes drawn as one outline, a lozenge at the heart.
    let lr = r * 0.5;
    let t = (2.0f32).max(r * 0.09);
    let off: [[f32; 2]; 4] = [[-lr, 0.0], [lr, 0.0], [0.0, -lr], [0.0, lr]];
    for o in &off {
        canvas_disc_aa(c, cx + o[0], cy + o[1], lr, ink, 1.0);
    }
    for o in &off {
        canvas_disc_aa(c, cx + o[0], cy + o[1], lr - t, bg, 1.0);
    }
    canvas_lozenge(c, cx, cy, r * 0.32, ink);
    // (r * 0.32f - t * 1.4f: the first product is contracted with the subtraction, see fmla)
    canvas_lozenge(c, cx, cy, fmla(r, 0.32, -(t * 1.4)), bg);
    canvas_lozenge(c, cx, cy, r * 0.12, ink);
}

pub fn ui_init(dpi: f32) {
    let dpi = if dpi > 50.0 { dpi } else { 300.0 };
    G_DPI.set(dpi);
    G_SCALE.set(dpi / 300.0);
}
/// The density in use: what `ui_init` was last given, 300 where that was none.
pub fn ui_dpi() -> f32 {
    G_DPI.get()
}
/// scales a 300-dpi pixel size to the current dpi
pub fn ui_px(px_at_300dpi: f32) -> i32 {
    (px_at_300dpi * G_SCALE.get()).round_ties_even() as i32
}
/// The side of one unit in screen pixels, for a theme drawn in whole units (relief.rs): 4 at 300 dpi, the nearest whole
/// number at another density, 2 at the least.
pub fn ui_unit() -> i32 {
    ui_px(4.0).max(2)
}
/// `px` screen pixels as whole units, up: a line asked for in pixels is a line of whole units.
pub fn ui_units(px: i32) -> i32 {
    let u = ui_unit();
    (px.max(0) + u - 1) / u * u
}
/// body text px (~ 3.4 mm)
pub fn ui_text_size() -> f32 {
    44.0 * G_SCALE.get()
}
/// title text px (~ 5 mm)
pub fn ui_title_size() -> f32 {
    64.0 * G_SCALE.get()
}
/// small text px (~ 2.6 mm)
pub fn ui_small_size() -> f32 {
    34.0 * G_SCALE.get()
}

/// Material Design glyphs inside Terminess Nerd Font (codes from nerd-fonts glyphnames.json).
const K_ICON_CP: [u32; IconKind::COUNT] = {
    let mut k = [0u32; IconKind::COUNT];
    k[IconKind::Pencil as usize] = 0xF064F; // md-lead_pencil
    k[IconKind::MechPencil as usize] = 0xF0CB6; // md-pencil_outline
    k[IconKind::Ballpoint as usize] = 0xF03EA; // md-pen
    k[IconKind::Eraser as usize] = 0xF01FE; // md-eraser
    k[IconKind::Undo as usize] = 0xF054C; // md-undo
    k[IconKind::Redo as usize] = 0xF044E; // md-redo
    k[IconKind::Prev as usize] = 0xF0141; // md-chevron_left
    k[IconKind::Next as usize] = 0xF0142; // md-chevron_right
    k[IconKind::Plus as usize] = 0xF0415; // md-plus
    k[IconKind::Minus as usize] = 0xF0374; // md-minus
    k[IconKind::Close as usize] = 0xF0156; // md-close
    k[IconKind::Paper as usize] = 0xF09EE; // md-file_document_outline
    k[IconKind::Gear as usize] = 0xF0493; // md-cog
    k[IconKind::Library as usize] = 0xF125F; // md-bookshelf
    k[IconKind::Collapse as usize] = 0xF0615; // md-arrow_collapse
    k[IconKind::Expand as usize] = 0xF0616; // md-arrow_expand
    k[IconKind::Grip as usize] = 0xF01DB; // md-drag
    k[IconKind::Folder as usize] = 0xF024B; // md-folder
    k[IconKind::Notebook as usize] = 0xF082E; // md-notebook
    k[IconKind::More as usize] = 0xF01D8; // md-dots_horizontal
    k[IconKind::Share as usize] = 0xF05A9; // md-wifi
    k[IconKind::Trash as usize] = 0xF0A7A; // md-trash_can_outline
    k[IconKind::Check as usize] = 0xF012C; // md-check
    k[IconKind::Back as usize] = 0xF004D; // md-arrow_left
    k[IconKind::Target as usize] = 0xF01A3; // md-crosshairs
    k[IconKind::Exit as usize] = 0xF0206; // md-exit_to_app
    k[IconKind::Tune as usize] = 0xF062E; // md-tune
    k[IconKind::Gestures as usize] = 0xF07CB; // md-gesture
    k[IconKind::Rename as usize] = 0xF0455; // md-rename_box
    k[IconKind::FolderMove as usize] = 0xF0252; // md-folder_move
    k[IconKind::FolderPlus as usize] = 0xF0257; // md-folder_plus
    k[IconKind::Download as usize] = 0xF01DA; // md-download
    k[IconKind::Highlighter as usize] = 0xF0652; // md-marker
    k[IconKind::Broom as usize] = 0xF00E2; // md-broom
    k[IconKind::Brightness as usize] = 0xF00DF; // md-brightness_6
    k[IconKind::Invert as usize] = 0xF0301; // md-invert_colors
    k[IconKind::Fountain as usize] = 0xF0D12; // md-fountain_pen (the whole pen)
    k[IconKind::InkPen as usize] = 0xF06D3; // md-feather (a quill: the owner, 2026-12-05, issue #388)
    k[IconKind::Marker as usize] = 0xF0648; // md-grease_pencil
    k[IconKind::Up as usize] = 0xF0143; // md-chevron_up
    k[IconKind::Down as usize] = 0xF0140; // md-chevron_down
    k[IconKind::Music as usize] = 0xF075A; // md-music
    k[IconKind::Castle as usize] = 0xF011A; // md-castle
    k[IconKind::Charcoal as usize] = 0xF00B5; // md-blur (grainy dots)
    k[IconKind::Calligraphy as usize] = 0xF0D13; // md-fountain_pen_tip (the nib: it is a broad-edge nib)
    k[IconKind::Language as usize] = 0xF05CA; // md-translate
    k[IconKind::Pin as usize] = 0xF0403; // md-pin
    k[IconKind::Grid as usize] = 0xF0570; // md-view_grid
    k[IconKind::Copy as usize] = 0xF018F; // md-content_copy
    k[IconKind::Link as usize] = 0xF0339; // md-link_variant
    k[IconKind::Live as usize] = 0xF0119; // md-cast_connected
    k[IconKind::Gamepad as usize] = 0xF0297; // md-gamepad_variant
    k[IconKind::Update as usize] = 0xF06B0; // md-update
    k[IconKind::Clock as usize] = 0xF0150; // md-clock_outline
    k[IconKind::Search as usize] = 0xF0349; // md-magnify
    k[IconKind::Eye as usize] = 0xF0208; // md-eye
    k[IconKind::LinkPlus as usize] = 0xF0C94; // md-link_plus
    k[IconKind::Bubbles as usize] = 0xF05E3; // md-chart_bubble
    k[IconKind::Lasso as usize] = 0xF0F03; // md-lasso
    k[IconKind::Hourglass as usize] = 0xF051F; // md-timer_sand
    k[IconKind::Font as usize] = 0xF06D6; // md-format_font
    k[IconKind::Ban as usize] = 0xF073A; // md-cancel
    k[IconKind::Files as usize] = 0xF0AB6; // md-file_cabinet
    k[IconKind::Image as usize] = 0xF02E9; // md-image
    k[IconKind::Pdf as usize] = 0xF0226; // md-file_pdf_box
    k[IconKind::FileOther as usize] = 0xF0214; // md-file
    k[IconKind::LinkOff as usize] = 0xF0338; // md-link_off
    k[IconKind::Sort as usize] = 0xF04BA; // md-sort
    k[IconKind::FolderOpen as usize] = 0xF0770; // md-folder_open
    k[IconKind::Home as usize] = 0xF02DC; // md-home
    k[IconKind::Calculator as usize] = 0xF00EC; // md-calculator
    k[IconKind::Package as usize] = 0xF03D7; // md-package_variant_closed
    // (the bundled Terminess subset carries these three by their nearest existing glyph: the icon
    // font is built from the app's needs, not the whole Nerd Font set; Calendar is a month's grid of
    // days, unlike the clock a schedule shows, #493)
    k[IconKind::Calendar as usize] = 0xF0570; // md-view_grid
    k[IconKind::Agenda as usize] = 0xF125F; // md-bookshelf (an agenda's list, clearer at 60 px)
    k[IconKind::Browser as usize] = 0xF0AB6; // md-file_cabinet
    k[IconKind::Wifi as usize] = 0xF05A9; // md-wifi
    k[IconKind::Bluetooth as usize] = 0xF0339; // md-link_variant (the closest glyph in the subset)
    k[IconKind::Keyboard as usize] = 0xF0570; // md-view_grid (the subset has no keyboard glyph)
    k[IconKind::Spray as usize] = 0xF0665; // md-spray (a spray can and its mist)
    k[IconKind::Shader as usize] = 0xF1813; // md-brush_variant (a broad flat brush, for the wash)
    k
};

/// The icon for a drawing tool (ToolKind value).
pub fn ui_tool_icon(tool: i32) -> IconKind {
    const K: [IconKind; 13] = [
        IconKind::Pencil,
        IconKind::MechPencil,
        IconKind::Ballpoint,
        IconKind::Eraser,
        IconKind::Highlighter,
        IconKind::Fountain,
        IconKind::InkPen, // (the retired fineliner, nowhere offered: the pen it was)
        IconKind::Marker,
        IconKind::Charcoal,
        IconKind::Calligraphy,
        IconKind::InkPen,
        IconKind::Spray,
        IconKind::Shader,
    ];
    const _: () = assert!(K.len() == TOOL_COUNT, "an icon for every tool");
    if tool >= 0 && (tool as usize) < K.len() {
        K[tool as usize]
    } else {
        IconKind::Pencil
    }
}
/// Icon glyph scaled to fit r (with a small inset), centered; a picture in whole pixels takes all of r.
pub fn ui_icon(c: &mut Canvas, k: IconKind, r: Rect, gray: u8) {
    if k == IconKind::None || K_ICON_CP[k as usize] == 0 {
        return;
    }
    match spec().icons {
        Icons::Glyph => {}
        Icons::Picture => return pixel_icon(c, k, font_icon_room(r), gray),
    }
    let inset = (if r.w < r.h { r.w } else { r.h }) / 10;
    font_draw_icon(c, FontFace::Regular, K_ICON_CP[k as usize], rect_inflate(r, -inset), gray,
    );
}
/// The editor's Smart shapes button's icon, no IconKind of its own: solid while shapes are made, in outline and struck
/// through while they are not. It takes all of r, as a glyph with no inset.
pub fn ui_shapes_icon(c: &mut Canvas, r: Rect, on: bool) {
    match spec().icons {
        Icons::Glyph => {
            font_draw_icon(c, FontFace::Regular, if on { 0xF0831 } else { 0xF0832 }, r, 0);
            if !on {
                canvas_slash(c, r, ui_px(4.0));
            }
        }
        Icons::Picture => pixel_picture(c, if on { &PIXEL_SHAPES } else { &PIXEL_SHAPES_OFF }, r, 0),
    }
}
/// The button of the profile page where its owner has no picture: a card with one on it and two lines. No glyph of the bundled
/// fonts is one, so it is drawn.
pub fn ui_card_icon(c: &mut Canvas, r: Rect) {
    match spec().icons {
        Icons::Glyph => {
            let (w, h, t) = (r.w, r.w * 3 / 4, ui_px(5.0));
            let card = Rect::new(r.x, r.y + (r.h - h) / 2, w, h);
            canvas_round_rect(c, card, ui_px(7.0), 0, false, t);
            let (side, gap) = (h / 2, t + ui_px(5.0));
            let y = card.y + (h - side) / 2;
            canvas_fill(c, Rect::new(card.x + gap, y, side, side), 0);
            let x = card.x + gap + side + ui_px(6.0);
            for y in [y, y + side - ui_px(4.0)] {
                canvas_fill(c, Rect::new(x, y, card.x + w - gap - x, ui_px(4.0)), 0);
            }
        }
        Icons::Picture => pixel_picture(c, &PIXEL_CARD, r, 0),
    }
}
/// A page tile whose preview is still being made (the Pages view's, a page picker's): an hourglass in
/// the middle of the tile, black, a third of its smaller side, drawn once with the tile and left until
/// the preview is drawn in its place. A page never shows one, so it never passes for a blank page.
pub fn ui_tile_loading(c: &mut Canvas, r: Rect) {
    let s = r.w.min(r.h) / 3;
    ui_icon(c, IconKind::Hourglass, Rect { x: r.x + (r.w - s) / 2, y: r.y + (r.h - s) / 2, w: s, h: s }, 0);
}
/// The same icon hollow: its outline in edge, a few px wide, around its shape in inside (the
/// surface under it, so the glyph reads as drawn in outline). A pen that draws white ink shows so.
pub fn ui_icon_hollow(c: &mut Canvas, k: IconKind, r: Rect, edge: u8, inside: u8) {
    match spec().icons {
        Icons::Glyph => {}
        Icons::Picture => return pixel_icon_hollow(c, k, font_icon_room(r), edge, inside),
    }
    // The glyph drawn in edge all round within t px (a disc of offsets), then in inside where it is.
    let t = ui_px(4.0);
    for dy in -t..=t {
        for dx in -t..=t {
            if (dx != 0 || dy != 0) && dx * dx + dy * dy <= t * t {
                ui_icon(c, k, Rect { x: r.x + dx, y: r.y + dy, w: r.w, h: r.h ,
                    }, edge,
                );
            }
        }
    }
    ui_icon(c, k, r, inside);
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ButtonStyle {
    #[default]
    Plain = 0,  // BTN_PLAIN
    Selected = 1,  // BTN_SELECTED
    Disabled = 2,  // BTN_DISABLED
    Primary = 3,  // BTN_PRIMARY
}
fn radius() -> i32 {
    // Classic is the modern rounded design (2.3, issue #209); Gothic keeps its carved corners.
    ui_px(spec().button_corner)
}

// In Gothic a button big enough for one has the inner line of a carved panel, 2 px wide, this far
// inside its edge.
fn carved(w: i32, h: i32) -> bool {
    match spec().button_edge {
        Edge::Carved => h >= ui_px(90.0) && w >= ui_px(90.0),
        Edge::Plain => false,
    }
}
fn carve_in(st: ButtonStyle) -> i32 {
    if st == ButtonStyle::Primary {
        ui_px(13.0)
    } else {
        ui_px(10.0)
    }
}
// How far a label stays from each side of its button: inside the edge, and inside the carved line
// where there is one, clear of it by 4 px (a word up to the edge's inset would run into it).
// (In a theme with relief: inside the line and the dots, of the room its heavy edge leaves.)
fn label_inset(carve: bool, relief: bool, st: ButtonStyle) -> i32 {
    if carve {
        carve_in(st) + ui_px(2.0) + ui_px(4.0)
    } else if relief {
        3 * ui_unit()
    } else {
        ui_px(8.0)
    }
}
// Whether a button w by h has a heavy edge: ui_room gives less than all of it.
fn heavy_edge(w: i32, h: i32) -> bool {
    ui_room(Rect::new(0, 0, w, h)).w < w
}
// What a button w by h, h high or as good as (a width that is not known yet: 90 px), keeps from its label's columns:
// the insets at both sides, and its heavy edge.
fn label_edges(w: i32, h: i32, st: ButtonStyle) -> i32 {
    2 * label_inset(carved(w, h), heavy_edge(w, h), st) + w - ui_room(Rect::new(0, 0, w, h)).w
}
// The height inside a button h high (and at least 90 px wide): the room less 8 px at the top and the bottom.
fn button_in_h(w: i32, h: i32) -> i32 {
    ui_room(Rect::new(0, 0, w, h)).h - 2 * ui_px(8.0)
}
// The height a label alone has in a button h high: what it has in a button with no heavy edge too, so that the names
// that go there on two lines do so in every theme.
fn label_in_h(h: i32) -> i32 {
    h - 2 * ui_px(8.0)
}
// A label's size under an icon, and a label's alone (before a long one shrinks), for a button
// whose inside (its rect less 8 px all round) is in_h tall.
fn icon_label_px(in_h: i32) -> f32 {
    ui_small_size().min(in_h as f32 * 0.28)
}
fn text_label_px(in_h: i32) -> f32 {
    ui_text_size().min(in_h as f32 * 0.6)
}

// How far to the right of the middle of its columns (lw px from lx) the label of the raised button r goes, on one line
// at ts or as much smaller as it needs, down to min: clear of the dots at the button's left when it is as wide as to
// meet them, by what is free at its right.
fn label_aside(r: Rect, lx: i32, lw: i32, label: &str, ts: f32, min: f32) -> i32 {
    match spec().light_edge {
        LightEdge::Dotted if relief_fits(r) => {
            let px = font_fit_px(FontFace::Caps, ts, min, label, lw);
            if px <= 0.0 {
                return 0;
            }
            let w = font_measure(FontFace::Caps, px, label);
            let (x, clear) = (lx + (lw - w) / 2, ui_icon_within(r, r));
            (clear.x - x).min(clear.x + clear.w - x - w).max(0)
        }
        LightEdge::Bare | LightEdge::Dotted => 0,
    }
}

// ui_button, with a label alone drawn at text_px when that is not 0 (one line at that size, else
// two), not at the size of its own that fits.
fn button(c: &mut Canvas, r: Rect, icon: IconKind, label: &str, st: ButtonStyle, text_px: f32) {
    let fg = ui_ink(st);
    let edge: u8 = if st == ButtonStyle::Disabled { 170 } else { 0 };
    ui_state_box(c, r, radius(), st, if st == ButtonStyle::Primary { ui_px(6.0) } else { ui_px(3.0) });
    let carve = carved(r.w, r.h);
    if carve {
        // The inner line of a carved panel.
        let inset = carve_in(st);
        ui_frame_exact(
            c,
            rect_inflate(r, -inset),
            radius() - inset / 3,
            if st == ButtonStyle::Selected { 255 } else { edge },
            false,
            ui_px(2.0),
        );
    }
    let has_label = !label.is_empty();
    let room = ui_room(r);
    let inner = rect_inflate(room, -ui_px(8.0));
    let li = label_inset(carve, heavy_edge(r.w, r.h), st);
    let lx = room.x + li;
    let lw = room.w - 2 * li; // the label's columns
    if icon != IconKind::None && has_label {
        let ts = icon_label_px(inner.h);
        let lh = (ts * 1.15) as i32;
        ui_icon(c, icon, ui_icon_within(r, Rect { h: inner.h - lh, ..inner }), fg);
        let lr = Rect { x: lx, y: inner.y + inner.h - lh - ui_px(spec().button_label_lift), w: lw, h: lh ,
        };
        font_draw_centered(c, FontFace::Caps, ts, lr, label, fg);
    } else if icon != IconKind::None {
        ui_icon(c, icon, rect_inflate(inner, -ui_px(6.0)), fg);
    } else if has_label {
        // A label too long for the button (a translation) takes the small size, then two lines.
        let h = label_in_h(r.h);
        let ts = if text_px > 0.0 { text_px } else { text_label_px(h) };
        let min = if text_px > 0.0 { ts } else { ts.min(ui_small_size()) };
        ui_text(
            c,
            FontFace::Caps,
            ts,
            min,
            Rect { x: lx + label_aside(r, lx, lw, label, ts, min), y: room.y + (room.h - h) / 2, w: lw, h ,
            },
            label,
            2,
            true,
            fg,
        );
    }
    ui_cut_face(c, r, st);
}

/// The box of a control in the state `st`, its line t wide: black for the chosen one, its outline gray or dotted for
/// one that does nothing now.
pub fn ui_state_box(c: &mut Canvas, r: Rect, radius: i32, st: ButtonStyle, t: i32) {
    match st {
        ButtonStyle::Selected => ui_black_box(c, r, radius, t),
        ButtonStyle::Disabled => ui_box(c, r, radius, crate::globalui::GUI_GRAY_DISABLED, t),
        ButtonStyle::Plain | ButtonStyle::Primary => ui_box(c, r, radius, 0, t),
    }
}

/// A black box in the theme's shape: the chosen one of a set, with white text and icon.
fn ui_black_box(c: &mut Canvas, r: Rect, radius: i32, t: i32) {
    ui_frame(c, r, radius, 0, true, 0);
    ui_frame(c, r, radius, 0, false, t);
}

/// Icon above label if both given; selected = inverted (black fill, white glyph). The label keeps
/// inside the button's edge, and in Gothic inside the carved inner line of a button at least 90 px
/// each way, 4 px clear of it. A label alone that is too long for its button (a translation) takes
/// a smaller size, down to the small one, then two lines (ui_text).
pub fn ui_button(c: &mut Canvas, r: Rect, icon: IconKind, label: &str, st: ButtonStyle) {
    button(c, r, icon, label, st, 0.0);
}
/// A button with its icon alone, drawn hollow (ui_icon_hollow) where ui_button draws it: the
/// editor's panel shows the pen in use so while it draws white ink.
pub fn ui_button_hollow(c: &mut Canvas, r: Rect, icon: IconKind, st: ButtonStyle) {
    button(c, r, IconKind::None, "", st, 0.0);
    let bg: u8 = if st == ButtonStyle::Selected { 0 } else { 255 };
    ui_icon_hollow(c, icon, rect_inflate(rect_inflate(ui_room(r), -ui_px(8.0)), -ui_px(6.0)), ui_ink(st), bg,
    ); // where button() puts it
}
/// The size ui_button draws a label alone at in r (the small size where it takes two lines), and
/// such a button with its label at px instead (one line at px, else two): a grid of buttons draws
/// every label at the smallest size any of them needs, rather than each at its own. (A label that in a pixel font
/// goes on its two lines only a whole step under the small size, font_label_px, needs that; and where a list's labels
/// keep one size, one that two lines at the usual size hold needs no other.)
pub fn ui_button_text_px(r: Rect, label: &str, st: ButtonStyle) -> f32 {
    if label.is_empty() {
        return 0.0;
    }
    let in_h = label_in_h(r.h);
    let ts = text_label_px(in_h);
    let min = ts.min(ui_small_size());
    let w = r.w - label_edges(r.w, r.h, st);
    let s = font_fit_px(FontFace::Caps, ts, min, label, w);
    if s < ts && two_lines_at(FontFace::Caps, ts, Rect { w, h: in_h, ..r }, label, 2) {
        ts
    } else if s > 0.0 {
        s
    } else {
        font_label_px(FontFace::Caps, min, label, w, text_lines(FontFace::Caps, min, in_h, 2))
    }
}
pub fn ui_button_text_at(c: &mut Canvas, r: Rect, label: &str, st: ButtonStyle, px: f32) {
    button(c, r, IconKind::None, label, st, px);
}
/// The width a button h px tall (and at least 90 px wide) needs to show its label whole at its
/// usual size, under its icon or alone: a row of buttons widens to the widest need, so that a
/// longer translation fits. In a theme whose raised boxes have dots inside them there is white between those and the
/// label too, which a button of a given width goes without.
pub fn ui_button_need_w(h: i32, icon: IconKind, label: &str, st: ButtonStyle) -> i32 {
    if label.is_empty() {
        return 0;
    }
    let ts = if icon != IconKind::None { icon_label_px(button_in_h(ui_px(90.0), h)) } else { text_label_px(label_in_h(h)) };
    let air = match spec().light_edge {
        LightEdge::Dotted => 4 * ui_unit(),
        LightEdge::Bare => 0,
    };
    font_measure(FontFace::Caps, ts, label) + label_edges(ui_px(90.0), h, st) + air
}
/// The width a button h px tall (and at least 90 px wide) needs to show its label alone whole at the small size, on
/// the two lines a label too long for its button takes (ui_text): the label on one line, or broken at the space that
/// leaves the longer line shortest, with the label's insets. For a row that shares its width by what its labels need
/// (the selection's bar's second row, select.rs), so that a translation that goes on two lines cuts no word.
pub fn ui_button_two_line_w(h: i32, label: &str, st: ButtonStyle) -> i32 {
    if label.is_empty() {
        return 0;
    }
    let px = text_label_px(label_in_h(h)).min(ui_small_size());
    let m = |t: &str| font_measure(FontFace::Caps, px, t.trim());
    let best = label.match_indices(' ').map(|(i, _)| m(&label[..i]).max(m(&label[i + 1..]))).fold(m(label), i32::min);
    best + label_edges(ui_px(90.0), h, st)
}

// ---- rows and lists: the one Settings row design ----

/// The room a card keeps between its border and what it draws (a row's icon, a page's heading).
pub fn ui_row_pad() -> i32 {
    ui_px(30.0)
}
/// The room between a row's icon and its label.
pub fn ui_row_gap() -> i32 {
    ui_px(24.0)
}
/// The room between two rows of a list.
pub fn ui_row_space() -> i32 {
    ui_px(16.0)
}
/// The side of a row's icon.
pub fn ui_row_icon() -> i32 {
    ui_px(60.0)
}
/// The radius of a Settings card's corners (`ui_card`), in the theme's shape.
pub fn ui_card_radius() -> i32 {
    ui_px(spec().card_corner)
}
/// The width of a card's outline.
pub fn ui_line() -> i32 {
    ui_stroke(ui_px(3.0))
}

/// A Settings card: the one shape a row, a choice or a control sits in, from the main page to About.
/// The chosen one is filled; the rest are outlined (a disabled one in gray) or raised, all at one radius. What a card
/// holds is centred in its `ui_room`.
pub fn ui_card(c: &mut Canvas, r: Rect, st: ButtonStyle) {
    match (spec().relief, st) {
        (Relief::Bevel, _) => ui_state_box(c, r, ui_card_radius(), st, ui_line()),
        (Relief::Flat, ButtonStyle::Selected) => ui_frame(c, r, ui_card_radius(), 0, true, 0),
        // (the outline alone: the page under a card is white)
        (Relief::Flat, ButtonStyle::Disabled) => ui_frame(c, r, ui_card_radius(), crate::globalui::GUI_GRAY_DISABLED, false, ui_line()),
        (Relief::Flat, ButtonStyle::Plain | ButtonStyle::Primary) => ui_frame(c, r, ui_card_radius(), 0, false, ui_line()),
    }
}

/// The box of one line of a list, all of it inside r: a card (`ui_card`), or in a theme that rules its lists
/// (theme.rs, RowShape::Ruled) the page's white over a line of dots, and black for the chosen one. What the line holds
/// stands where a card would have it, in its `ui_room`.
pub fn ui_row_box(c: &mut Canvas, r: Rect, st: ButtonStyle) {
    if !ruled_row(c, r, st) {
        ui_card(c, r, st);
    }
}

/// The same for a list whose lines are boxes as buttons are (`ui_state_box`): a menu's.
pub fn ui_row_state_box(c: &mut Canvas, r: Rect, radius: i32, st: ButtonStyle, t: i32) {
    if !ruled_row(c, r, st) {
        ui_state_box(c, r, radius, st, t);
    }
}

/// The same for a plain line of a popup's list that ends at the popup's own edge: the `last` of them has no line of dots
/// under it, which would run along that edge.
pub fn ui_row_end_box(c: &mut Canvas, r: Rect, radius: i32, t: i32, last: bool) {
    match spec().rows {
        RowShape::Ruled if last => canvas_fill(c, r, 255),
        RowShape::Card | RowShape::Ruled => ui_row_state_box(c, r, radius, ButtonStyle::Plain, t),
    }
}

/// The same for one of several that may be picked, in a line t wide that is `thick` for a picked one; a theme that rules
/// its lists has that one black. Returns the ink of what stands in it.
pub fn ui_row_pick_box(c: &mut Canvas, r: Rect, radius: i32, picked: bool, thick: i32, t: i32) -> u8 {
    let st = if picked { ButtonStyle::Selected } else { ButtonStyle::Plain };
    if ruled_row(c, r, st) {
        return ui_ink(st);
    }
    ui_box(c, r, radius, 0, if picked { thick } else { t });
    0
}

// A line of a list in a theme that rules its lists; false where it is a box: in one that does not, and the main one of
// a set.
fn ruled_row(c: &mut Canvas, r: Rect, st: ButtonStyle) -> bool {
    match (spec().rows, st) {
        (RowShape::Card, _) | (RowShape::Ruled, ButtonStyle::Primary) => return false,
        (RowShape::Ruled, ButtonStyle::Selected) => canvas_fill(c, r, 0),
        (RowShape::Ruled, ButtonStyle::Plain | ButtonStyle::Disabled) => {
            let u = ui_unit();
            canvas_fill(c, r, 255);
            dots_across(c, r.x, r.x + r.w, r.y + r.h - u, 0);
        }
    }
    true
}

/// The size of a label that a list draws smaller than its other labels: the small size, or the text's own where the
/// labels of a list keep one size.
pub fn ui_row_small_size() -> f32 {
    match spec().label_fit {
        LabelFit::Each => ui_small_size(),
        LabelFit::Together => ui_text_size(),
    }
}

/// Whether a list's lines have no boxes of their own.
pub fn ui_lists_are_ruled() -> bool {
    match spec().rows {
        RowShape::Card => false,
        RowShape::Ruled => true,
    }
}

/// The box of a line that says something and does nothing: a card, or nothing at all in a theme that rules its lists. Its
/// text is as the page's there, and gray on a card.
pub fn ui_note_box(c: &mut Canvas, r: Rect, st: ButtonStyle) -> ButtonStyle {
    match spec().rows {
        RowShape::Card => {
            ui_card(c, r, st);
            st
        }
        RowShape::Ruled => {
            canvas_fill(c, r, 255);
            ButtonStyle::Plain
        }
    }
}

/// The boxes of a list that is one choice (Settings' categories), `rows` from top to bottom and `on` the chosen one: a
/// card each, or in a theme that rules its lists one well round them all, lines of dots between them and the chosen one
/// black out to the well's edges. What each holds is `ui_row_face`'s.
pub fn ui_row_well(c: &mut Canvas, rows: &[Rect], on: Option<usize>) {
    match spec().rows {
        RowShape::Card => {
            for (i, r) in rows.iter().enumerate() {
                ui_card(c, *r, if on == Some(i) { ButtonStyle::Selected } else { ButtonStyle::Plain });
            }
        }
        RowShape::Ruled => {
            let u = ui_unit();
            let all = rows.iter().fold(RECT_EMPTY, |a, r| rect_union(a, *r));
            if rect_is_empty(all) {
                return;
            }
            relief_well(c, all, 2, spec().light_edge, 255);
            for (i, p) in rows.windows(2).enumerate() {
                if on != Some(i) && on != Some(i + 1) {
                    let (a, b) = (p[0].y + p[0].h, p[1].y);
                    dots_across(c, all.x + 4 * u, all.x + all.w - 3 * u, a + (b - a - u) / 2, 0);
                }
            }
            if let Some(r) = on.and_then(|i| rows.get(i)) {
                canvas_fill(c, *r, 0);
            }
        }
    }
}

/// Settings' switch, at the right end of its card: a track with the knob at the side its state is on,
/// as Updates' branch has it and every on/off row in Settings.
pub fn ui_switch(c: &mut Canvas, r: Rect, on: bool) {
    // (shorter rows, as the two-column sheets have, get a smaller switch: the same shape to scale)
    let sw_h = ui_px(62.0).min(r.h - ui_px(12.0)).max(ui_px(24.0));
    let sw_w = sw_h * 120 / 62;
    let track = Rect::new(r.x + r.w - ui_px(30.0) - sw_w, r.y + (r.h - sw_h) / 2, sw_w, sw_h);
    match spec().relief {
        Relief::Bevel => {
            // A well with a raised knob in it a unit clear of its edges; when on, black, and the knob a white square as large.
            let u = ui_unit();
            let track = Rect::new(track.x, track.y, track.w / u * u, track.h / u * u);
            let heavy = if relief_fits(track) { 2 } else { 1 };
            relief_well(c, track, heavy, LightEdge::Bare, if on { 0 } else { 255 });
            let kw = track.h - (heavy + 4) * u;
            let y = track.y + (track.h - kw) / 2 / u * u;
            if on {
                canvas_fill(c, Rect::new(track.x + track.w - (y - track.y) - kw, y, kw, kw), 255);
            } else {
                relief_knob(c, Rect::new(track.x + (heavy + 2) * u, track.y + (heavy + 2) * u, kw, kw), 1, 1);
            }
            return;
        }
        Relief::Flat => {}
    }
    ui_frame(c, track, sw_h / 2, 0, on, ui_px(3.0));
    let kw = sw_h * 46 / 62;
    let inset = sw_h * 8 / 62;
    let kx = if on { track.x + track.w - kw - inset } else { track.x + inset };
    ui_frame(c, Rect::new(kx, track.y + (track.h - kw) / 2, kw, kw), kw / 2, if on { 255 } else { 0 }, true, 0);
}
/// One row of any list drawn in the app's design: Settings' page, its submenus, the Display sheet.
/// An icon, a label, and an on/off switch at the right end when the row is a choice.
///
/// A list never draws a row itself: it lays out `ui_row_page`'s rects and calls `ui_row`, so a new
/// item needs no drawing code at all and looks like every other row in the app.
#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    pub icon: IconKind,
    pub label: &'a str,
    /// Plain, Selected (filled), Disabled (gray) or Primary.
    pub style: ButtonStyle,
    /// Bold for a heading of a list (Settings' categories), Regular for a row's label.
    pub font: FontFace,
    /// Some(on): an on/off switch at the right end, and the label keeps clear of it.
    pub switch: Option<bool>,
    /// true: the label holds a name from the device (ui_text_name's rules).
    pub name: bool,
    /// What the row is, where a theme draws the two apart.
    pub kind: RowKind,
}

/// What a `Row` is beside a line of its list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowKind {
    /// one of the list
    #[default]
    Line,
    /// a button that has a row's shape: Settings' Exit
    Button,
    /// it says something and does nothing: why a list is empty
    Note,
}

impl<'a> Row<'a> {
    /// A row that opens a page or a sheet.
    pub const fn new(icon: IconKind, label: &'a str) -> Row<'a> {
        Row { icon, label, style: ButtonStyle::Plain, font: FontFace::Regular, switch: None, name: false, kind: RowKind::Line }
    }
    /// An on/off row, its switch at the right end.
    pub const fn toggled(icon: IconKind, label: &'a str, on: bool) -> Row<'a> {
        Row { icon, label, style: ButtonStyle::Plain, font: FontFace::Regular, switch: Some(on), name: false, kind: RowKind::Line }
    }
    /// The row in use in a list of choices (a filled card, white on black).
    pub const fn selected(icon: IconKind, label: &'a str) -> Row<'a> {
        Row { icon, label, style: ButtonStyle::Selected, font: FontFace::Regular, switch: None, name: false, kind: RowKind::Line }
    }
    pub const fn bold(mut self) -> Row<'a> {
        self.font = FontFace::Bold;
        self
    }
    pub const fn named(mut self) -> Row<'a> {
        self.name = true;
        self
    }
    /// A button with a row's shape.
    pub const fn button(mut self) -> Row<'a> {
        self.kind = RowKind::Button;
        self
    }
    /// A row that says something and does nothing.
    pub const fn note(mut self) -> Row<'a> {
        self.style = ButtonStyle::Disabled;
        self.kind = RowKind::Note;
        self
    }
}

/// The one row every list draws: its box, its icon, its label, and the switch of an on/off row.
/// The label takes the room left between the icon and the switch and follows its rules (ui_text):
/// one line at the text size, a smaller size, or two lines before a translation is ever cut short.
pub fn ui_row(c: &mut Canvas, r: Rect, row: &Row) {
    ui_row_with(c, r, row, None);
}

/// The same row with an installed app's icon (its `.ico`, or its built-in fallback) in the icon
/// slot instead of `row.icon`.
pub fn ui_row_app_icon(c: &mut Canvas, r: Rect, row: &Row, icon: &AppIcon) {
    ui_row_with(c, r, row, Some(icon));
}

/// What a row holds, on a box that is drawn already (`ui_row_well`).
pub fn ui_row_face(c: &mut Canvas, r: Rect, row: &Row) {
    row_face(c, r, row, None);
}

fn ui_row_with(c: &mut Canvas, r: Rect, row: &Row, app_icon: Option<&AppIcon>) {
    if r.w <= 0 || r.h <= 0 {
        return;
    }
    let mut row = *row;
    match row.kind {
        RowKind::Line => ui_row_box(c, r, row.style),
        RowKind::Button => ui_card(c, r, row.style),
        RowKind::Note => row.style = ui_note_box(c, r, row.style),
    }
    row_face(c, r, &row, app_icon);
}

fn row_face(c: &mut Canvas, r: Rect, row: &Row, app_icon: Option<&AppIcon>) {
    let (card, r) = (r, ui_room(r));
    let fg = ui_ink(row.style);
    let isz = ui_row_icon();
    let mut lx = r.x + ui_row_pad();
    if let Some(icon) = app_icon {
        icon.draw(c, Rect::new(lx, r.y + (r.h - isz) / 2, isz, isz), fg);
        lx += isz + ui_row_gap();
    } else if row.icon != IconKind::None {
        ui_icon(c, row.icon, Rect::new(lx, r.y + (r.h - isz) / 2, isz, isz), fg);
        lx += isz + ui_row_gap();
    }
    let mut lw = r.x + r.w - lx - ui_row_pad();
    if let Some(on) = row.switch {
        // (the switch keeps its own room at the card's right, as Settings' first page has it)
        lw = (lw - ui_px(170.0)).max(0);
        ui_switch(c, r, on);
    }
    let lr = Rect::new(lx, r.y, lw.max(0), r.h);
    if row.name {
        ui_text_name(c, row.font, ui_text_size(), ui_small_size(), lr, row.label, 2, fg);
    } else {
        ui_text(c, row.font, ui_text_size(), ui_small_size(), lr, row.label, 2, false, fg);
    }
    if row.style == ButtonStyle::Disabled {
        ui_cut(c, rect_inflate(card, -2 * ui_unit()));
    }
}

/// A page of rows laid out by `ui_row_page`: where each shows, which of the list it is, and the
/// arrows when the list takes more than one page.
#[derive(Clone, Debug, Default)]
pub struct RowPage {
    pub rows: Vec<Rect>,
    /// The index in the list of the first row shown.
    pub first: usize,
    pub page: i32,
    pub pages: i32,
    pub prev: Rect,
    pub next: Rect,
}

// How many rows fit h px at a comfortable height, and (when the list needs it) shorter rows and a
// narrower gap down to a touch target, then the rows one page holds.
pub(crate) fn row_fit(h: i32, n: usize, pref_h: i32, min_h: i32) -> (i32, i32, usize) {
    if n == 0 {
        return (pref_h.max(1), ui_row_space(), 1);
    }
    let n = n as i32;
    let min_h = clampi(min_h, ui_px(72.0), pref_h.max(1));
    let mut rh = pref_h.max(1);
    let mut gap = ui_row_space();
    if n * (rh + gap) > h {
        rh = clampi(h / n - gap, min_h, rh);
    }
    if n * (rh + gap) > h {
        gap = clampi(h / n - rh, ui_px(10.0), gap);
    }
    let per = (((h + gap) / (rh + gap)).max(1)) as usize;
    (rh, gap, per)
}

fn row_pages(n: usize, per: usize) -> i32 {
    if n == 0 {
        1
    } else {
        (n.div_ceil(per.max(1))) as i32
    }
}

/// What `ui_row_page` fits in an area `h` px high for a list of `n` rows: the rows' height, the gap between
/// them, the rows one page holds and the pages.
pub fn ui_row_page_fit(h: i32, n: usize, pref_h: i32, min_h: i32) -> (i32, i32, usize, i32) {
    let nav_h = ui_px(110.0);
    let (mut rh, mut gap, mut per) = row_fit(h, n, pref_h, min_h);
    let mut pages = row_pages(n, per);
    if pages > 1 {
        // A paged list keeps a strip at the foot for its arrows, and fits the rows above it.
        let (rh2, gap2, per2) = row_fit((h - nav_h).max(1), n, pref_h, min_h);
        rh = rh2;
        gap = gap2;
        per = per2;
        pages = row_pages(n, per);
    }
    (rh, gap, per, pages)
}

/// The rows of a list in `area`, as many as fit, paged when they do not: the layout every Settings
/// page and submenu shares. The caller keeps `page` (clamped here, and written back), draws each
/// rect with `ui_row`, and adds the hits. Adding an item to a list never changes this or its page.
pub fn ui_row_page(area: Rect, n: usize, page: i32, pref_h: i32, min_h: i32) -> RowPage {
    let (rh, gap, per, pages) = ui_row_page_fit(area.h, n, pref_h, min_h);
    let paged = pages > 1;
    let page = clampi(page, 0, pages - 1);
    let first = page as usize * per;
    let shown = n.saturating_sub(first).min(per);
    let mut rows = Vec::with_capacity(shown);
    for i in 0..shown {
        rows.push(Rect::new(area.x, area.y + i as i32 * (rh + gap), area.w, rh));
    }
    let (prev, next) = if paged {
        let (bw, bh) = ui_row_pager_button();
        let y = area.y + area.h - bh;
        (Rect::new(area.x, y, bw, bh), Rect::new(area.x + area.w - bw, y, bw, bh))
    } else {
        (RECT_EMPTY, RECT_EMPTY)
    };
    RowPage { rows, first, page, pages, prev, next }
}

/// The width and height of each of a paged list's arrows (`ui_row_page`).
pub fn ui_row_pager_button() -> (i32, i32) {
    (ui_px(130.0), ui_px(90.0))
}

/// The arrows and the page count under a paged list (ui_row_page's prev and next). A tap on them
/// is the caller's hit; an arrow with no page that way is drawn disabled.
pub fn ui_row_pager(c: &mut Canvas, p: &RowPage) {
    if p.pages <= 1 {
        return;
    }
    ui_button(c, p.prev, IconKind::Prev, "", if p.page > 0 { ButtonStyle::Plain } else { ButtonStyle::Disabled });
    ui_button(c, p.next, IconKind::Next, "", if p.page + 1 < p.pages { ButtonStyle::Plain } else { ButtonStyle::Disabled });
    let count = format!("{}/{}", p.page + 1, p.pages);
    font_draw_centered(
        c,
        spec().count_face,
        ui_small_size(),
        Rect::new(p.prev.x + p.prev.w, p.prev.y, (p.next.x - p.prev.x - p.prev.w).max(0), p.prev.h),
        &count,
        0,
    );
}

/// Horizontal slider: label + value text on the left, track on the right.
/// value_text may be NULL (then "%.2f unit" is shown).
#[derive(Clone, Copy, Debug, Default)]
pub struct Slider {
    /// whole row
    pub r: Rect,
    /// filled in by ui_slider_layout
    pub track: Rect,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub value: f32,
    pub label: &'static str,
    pub unit: &'static str,
    /// the label's and value's part of the row, left of the track (0: 42% of the row)
    pub text_w: i32,
}
/// The width of a slider's label and value part (Slider::text_w, or 42% of the row).
fn slider_text_w(s: &Slider, row_w: i32) -> i32 {
    if s.text_w > 0 { s.text_w } else { row_w * 42 / 100 }
}
pub fn ui_slider_layout(s: &mut Slider, row: Rect) {
    s.r = row;
    let label_w = slider_text_w(s, row.w);
    let knob = ui_px(26.0);
    s.track = Rect { x: row.x + label_w + knob, y: row.y + row.h / 2 - ui_px(5.0), w: row.w - label_w - 2 * knob, h: ui_px(10.0) ,
    };
}
fn slider_t(s: &Slider) -> f32 {
    if s.max > s.min {
        clampf((s.value - s.min) / (s.max - s.min), 0.0, 1.0)
    } else {
        0.0
    }
}

/// The knob's radius (the Gothic lozenge is wider than the gap ui_slider_layout leaves it).
pub fn ui_slider_knob_radius() -> i32 {
    match spec().slider {
        SliderShape::Groove => ui_px(32.0),
        SliderShape::Track => ui_px(26.0),
        SliderShape::Bar => 7 * ui_unit(),
    }
}

pub fn ui_slider_draw(c: &mut Canvas, s: &Slider, value_text: Option<&str>) {
    let clear = match spec().slider {
        SliderShape::Groove | SliderShape::Track => s.r,
        SliderShape::Bar => {
            // (the line its text and its knob stand in, clear of the edges of a card that is no higher than the row)
            let h = (2 * ui_slider_knob_radius()).max(ui_text_size() as i32 + 2 * ui_unit()).min(s.r.h);
            Rect::new(s.r.x, s.r.y + (s.r.h - h) / 2, s.r.w, h)
        }
    };
    canvas_fill(c, clear, 255);
    let label_w = slider_text_w(s, s.r.w);
    let mut vbuf = String::new();
    let value_text: &str = match value_text {
        Some(t) => t,
        None => {
            csnprintf!(&mut vbuf, 48, "%.2f%s%s", s.value, if s.unit.is_empty() { "" } else { " " }, s.unit);
            &vbuf
        }
    };
    let ts = ui_text_size();
    let vw = font_measure(FontFace::Bold, ts, value_text);
    let lr = Rect { x: s.r.x, y: s.r.y, w: label_w - vw - ui_px(16.0), h: s.r.h ,
    };
    font_draw_left(c, FontFace::Regular, ts, lr, s.label, 0);
    font_draw_left(c, FontFace::Bold, ts, Rect { x: s.r.x + label_w - vw, y: s.r.y, w: vw + 2, h: s.r.h ,
        }, value_text, 0,
    );
    let tr = s.track;
    let t = slider_t(s);
    let fx = tr.x + (t * tr.w as f32).round_ties_even() as i32;
    let cy = tr.y as f32 + tr.h as f32 / 2.0;
    match spec().slider {
        SliderShape::Groove => {
            // A groove of two hairlines, filled solid up to a lozenge knob.
            canvas_hline(c, tr.x, tr.x + tr.w, tr.y, ui_px(2.0), 0);
            canvas_hline(c, tr.x, tr.x + tr.w, tr.y + tr.h - ui_px(2.0), ui_px(2.0), 0,
            );
            canvas_fill(c, Rect { x: tr.x, y: tr.y, w: fx - tr.x, h: tr.h ,
                }, 0,
            );
            canvas_lozenge(c, fx as f32, cy, ui_slider_knob_radius() as f32, 0);
            canvas_lozenge(c, fx as f32, cy, ui_px(20.0) as f32, 255);
            canvas_lozenge(c, fx as f32, cy, ui_px(10.0) as f32, 0);
        }
        SliderShape::Track => {
            canvas_round_rect(c, tr, tr.h / 2, 190, true, 0);
            canvas_round_rect(c, Rect { x: tr.x, y: tr.y, w: fx - tr.x + tr.h / 2, h: tr.h ,
                }, tr.h / 2, 0, true, 0,
            );
            canvas_disc_aa(c, fx as f32, cy, ui_slider_knob_radius() as f32, 0, 1.0);
            canvas_disc_aa(c, fx as f32, cy, ui_px(12.0) as f32, 255, 1.0);
        }
        SliderShape::Bar => {
            // A bar three units high, black up to a raised knob that stands across it.
            let (u, k) = (ui_unit(), ui_slider_knob_radius());
            let mid = tr.y + tr.h / 2;
            let bar = Rect::new(tr.x, mid - u - u / 2, tr.w, 3 * u);
            relief_knob(c, bar, 1, 0);
            // (ten units wide, it goes no more than two past the bar's ends: the value's text stands beside the first)
            let x = tr.x - 2 * u + (t * (tr.w - 6 * u) as f32).round_ties_even() as i32;
            canvas_fill(c, Rect::new(bar.x, bar.y, (x - bar.x).max(0), bar.h), 0);
            relief_knob(c, Rect::new(x, mid - k, 10 * u, 2 * k), 1, 2);
        }
    }
}
fn slider_set_value(s: &mut Slider, mut v: f32) -> bool {
    if s.step > 0.0 {
        // (min + roundf(..) * step is one contracted multiply-add in the C build: fmla)
        v = fmla(((v - s.min) / s.step).round(), s.step, s.min);
    }
    v = clampf(v, s.min, s.max);
    if (v - s.value).abs() < 1e-6 {
        return false;
    }
    s.value = v;
    true
}

/// Maps an x coordinate to a snapped value; returns true if the value changed.
pub fn ui_slider_set_from_x(s: &mut Slider, x: f32) -> bool {
    let t = if s.track.w > 0 { clampf((x - s.track.x as f32) / s.track.w as f32, 0.0, 1.0) } else { 0.0 };
    slider_set_value(s, fmla(t, s.max - s.min, s.min))
}
/// Within a knob-height band, the value tracks the pointer directly. After a short hold,
/// dragging outside it reduces sensitivity with distance. Fractional motion is retained.
#[derive(Clone, Copy, Debug, Default)]
pub struct SliderDrag {
    pub x: f32,
    pub value: f32,
    pub started: u32,
    pub held: bool,
}
pub fn ui_slider_drag_begin(s: &Slider, drag: &mut SliderDrag, x: f32, now: u32) {
    *drag = SliderDrag { x, value: s.value, started: now, held: false ,
    };
}
pub fn ui_slider_drag_to(s: &mut Slider, drag: &mut SliderDrag, x: f32, y: f32, now: u32) -> bool {
    if now.wrapping_sub(drag.started) >= 350 {
        drag.held = true;
    }
    let distance = (y - fmla(s.track.h as f32, 0.5, s.track.y as f32)).abs();
    let changed;
    // In a band as tall as the visible knob, catch up to the pointer and track it directly.
    // Leaving that band after a hold resumes fine motion from the current value.
    if !drag.held || distance <= ui_slider_knob_radius() as f32 {
        changed = ui_slider_set_from_x(s, x);
        drag.value = s.value;
    } else {
        let gain = (0.01f32).max((0.25f32).powf(distance / ui_px(80.0) as f32));
        if s.track.w > 0 {
            // (value += step * gain: the product is contracted with the addition in the C build: fmla)
            drag.value = fmla((x - drag.x) * (s.max - s.min) / s.track.w as f32, gain, drag.value,
            );
        }
        drag.value = clampf(drag.value, s.min, s.max);
        changed = slider_set_value(s, drag.value);
    }
    drag.x = x;
    changed
}


/// The content rect ui_sheet returns for card, with a title or without, before anything is drawn:
/// what a sheet's edges and title take, for a sheet sized to what it holds (about.rs).
pub fn ui_sheet_inner(card: Rect, titled: bool) -> Rect {
    let t = spec();
    if titled {
        let th = ui_px(t.sheet_title_h);
        rect_inflate(Rect { y: card.y + th, h: card.h - th, ..card }, -ui_px(t.sheet_inset))
    } else {
        rect_inflate(card, -ui_px(t.sheet_bare_inset))
    }
}

/// How deep a sheet's shade is, in units.
const SHADE_DEEP: i32 = 4;

/// A sheet's panel in card, all of it inside the rect: the theme's shape in a thick border, or raised by a heavier edge
/// than a button's, with the shade it casts beside it.
fn ui_sheet_box(c: &mut Canvas, card: Rect) {
    let t = spec();
    match t.relief {
        Relief::Flat => {
            ui_frame_exact(c, card, ui_px(t.sheet_corner), 255, true, 0);
            ui_frame_exact(c, card, ui_px(t.sheet_corner), 0, false, ui_px(6.0));
        }
        Relief::Bevel => relief_raised(c, ui_sheet_room(card), 1, 3, t.light_edge),
    }
    match t.sheet_shade {
        Shade::Bare => {}
        Shade::Checker => relief_shade(c, ui_sheet_room(card), SHADE_DEEP),
    }
}

/// The panel itself in a sheet's rect: all of it, or what its shade leaves.
pub fn ui_sheet_room(card: Rect) -> Rect {
    match spec().sheet_shade {
        Shade::Bare => card,
        Shade::Checker => Rect::new(card.x, card.y, card.w - SHADE_DEEP * ui_unit(), card.h - SHADE_DEEP * ui_unit()),
    }
}

/// The size of a sheet's title that `ui_sheet` centres over a groove, and the rect it is centred in: larger than the
/// other sheets' where the title has the room.
fn etched_title(card: Rect, title: &str) -> (f32, Rect) {
    let t = spec();
    let room = ui_sheet_room(card);
    let r = Rect::new(room.x + ui_px(60.0), room.y + 2 * ui_unit(), room.w - ui_px(120.0), ui_px(t.sheet_title_h) - 3 * ui_unit());
    let px = font_fit_px(t.sheet_title_face, ui_title_size() * t.sheet_title_size, ui_title_size(), title, r.w);
    (if px > 0.0 { px } else { ui_title_size() }, r)
}

/// Where a sheet's title drawn by `ui_sheet` in card starts and ends: what a screen puts beside it is clear of the two.
pub fn ui_sheet_title_span(card: Rect, title: &str) -> (i32, i32) {
    let t = spec();
    let w = |px: f32| font_measure(t.sheet_title_face, px, title);
    match t.sheet_title {
        SheetTitle::Centred => {
            let tw = w(ui_title_size());
            (card.x + ui_px(80.0) + (card.w - ui_px(160.0) - tw) / 2, card.x + card.w / 2 + tw / 2)
        }
        SheetTitle::Left => (card.x + ui_px(40.0), card.x + ui_px(40.0) + w(ui_title_size())),
        SheetTitle::CentredEtched => {
            let (px, r) = etched_title(card, title);
            let x = r.x + (r.w - w(px)) / 2;
            (x, x + w(px))
        }
    }
}

/// Modal sheet: dims nothing (e-ink), draws a white card with a thick border + title bar.
/// Returns the content rect inside the card (ui_sheet_inner's).
pub fn ui_sheet(c: &mut Canvas, card: Rect, title: &str) -> Rect {
    let t = spec();
    ui_sheet_box(c, card);
    match t.sheet_edge {
        Edge::Carved => ui_frame_exact(c, rect_inflate(card, -ui_px(16.0)), ui_px(26.0), 0, false, ui_px(2.0)),
        Edge::Plain => {}
    }
    if title.is_empty() {
        return ui_sheet_inner(card, false);
    }
    let th = ui_px(t.sheet_title_h);
    match t.sheet_title {
        SheetTitle::Centred => {
            font_draw_centered(
                c,
                t.sheet_title_face,
                ui_title_size(),
                Rect { x: card.x + ui_px(80.0), y: card.y + ui_px(10.0), w: card.w - ui_px(160.0), h: th - ui_px(20.0) ,
                },
                title,
                0,
            );
            ui_ornament(c, card.x + ui_px(60.0), card.x + card.w - ui_px(60.0), card.y + th, 0,
            );
        }
        SheetTitle::Left => font_draw_left(
            c,
            t.sheet_title_face,
            ui_title_size(),
            Rect { x: card.x + ui_px(40.0), y: card.y, w: card.w - ui_px(80.0), h: th ,
            },
            title,
            0,
        ),
        SheetTitle::CentredEtched => {
            let (px, r) = etched_title(card, title);
            font_draw_centered(c, t.sheet_title_face, px, r, title, 0);
            // (as wide as what the sheet holds)
            let inner = ui_sheet_inner(card, true);
            relief_groove(c, inner.x, inner.x + inner.w, card.y + th - ui_unit());
        }
    }
    ui_sheet_inner(card, true)
}
// A toast is one line of text, or two at the same size when it needs them: the box grows by a
// line, as wide as the longer line needs, and keeps the ends of a one-line box (Gothic's points,
// Classic's round ends), which the text stays clear of.
fn toast_one_h() -> i32 {
    ui_px(110.0)
}
fn toast_inset() -> i32 {
    ui_px(spec().toast_inset)
}

/// Toast-style message box centered near the bottom of the screen: one line, or two (taller) for
/// text that needs them; what two lines cannot hold ends in "...".
pub fn ui_toast_rect(screen: Rect, msg: &str) -> Rect {
    let ts = ui_text_size();
    let max_w = screen.w - ui_px(60.0);
    let mut w = font_measure(FontFace::Bold, ts, msg) + ui_px(100.0);
    let mut h = toast_one_h();
    if w > max_w {
        w = max_w;
        let mut widest = 0;
        let lines = font_wrap_lines(FontFace::Bold, ts, msg, ui_toast_room(screen), Some(&mut widest),
        );
        if lines > 1 {
            h += font_ascent(FontFace::Bold, ts) + font_descent(FontFace::Bold, ts);
        }
        if lines == 2 && widest + ui_px(100.0) < max_w {
            w = widest + ui_px(100.0);
        }
    }
    Rect { x: screen.x + (screen.w - w) / 2, y: screen.y + screen.h - h - ui_px(120.0), w, h ,
    }
}
/// The tallest ui_toast_rect makes, in either theme: two one-line boxes. Its second line adds a line's
/// ascent and descent at the body size (44 px at 300 dpi), never as much as a one-line box (110 px). Live
/// view's toast layer is no bigger than the screen's longer side times this (live.rs, live_start).
pub fn ui_toast_max_h() -> i32 {
    2 * toast_one_h()
}
pub fn ui_toast(c: &mut Canvas, screen: Rect, msg: &str) {
    ui_toast_at(c, ui_toast_rect(screen, msg), msg);
}
/// r: ui_toast_rect's, moved as the app needs
pub fn ui_toast_at(c: &mut Canvas, r: Rect, msg: &str) {
    let ts = ui_text_size();
    let ends = toast_one_h() / 2; // the ends' depth (or radius): half a one-line box
    let (mut tr, mut ink) = (rect_inflate(r, -toast_inset()), 255);
    match spec().relief {
        // (Gothic: a black banner with pointed ends and a white inner line)
        Relief::Flat => ui_frame_exact(c, r, ends, 0, true, 0),
        // (raised and white, its text black, in the room its heavy edge leaves)
        Relief::Bevel => {
            relief_raised(c, r, 1, 2, spec().light_edge);
            tr = Rect { x: tr.x - ui_unit(), y: tr.y - ui_unit(), ..tr };
            ink = 0;
        }
    }
    match spec().toast_edge {
        Edge::Carved => ui_frame_exact(c, rect_inflate(r, -ui_px(9.0)), ends - ui_px(9.0), 255, false, ui_px(2.0)),
        Edge::Plain => {}
    }
    if r.h > toast_one_h() {
        font_draw_wrapped(c, FontFace::Bold, ts, tr, msg, 2, 0, true, ink);
    } else {
        font_draw_centered(c, FontFace::Bold, ts, tr, msg, ink);
    }
}
/// the widest a toast's line can be on that screen (px)
pub fn ui_toast_room(screen: Rect) -> i32 {
    screen.w - ui_px(60.0) - 2 * toast_inset()
}
pub fn ui_checkbox(c: &mut Canvas, r: Rect, label: &str, checked: bool) {
    canvas_fill(c, r, 255);
    let bs = ui_px(64.0);
    let b = Rect { x: r.x, y: r.y + (r.h - bs) / 2, w: bs, h: bs ,
    };
    match spec().checkbox {
        Checkbox::Lozenge => {
            // A lozenge, filled when ticked.
            let cx = b.x as f32 + bs as f32 / 2.0;
            let cy = b.y as f32 + bs as f32 / 2.0;
            let rr = bs as f32 / 2.0 + ui_px(4.0) as f32;
            canvas_lozenge(c, cx, cy, rr, 0);
            canvas_lozenge(c, cx, cy, rr - ui_px(5.0) as f32, 255);
            if checked {
                canvas_lozenge(c, cx, cy, rr - ui_px(14.0) as f32, 0);
            }
        }
        Checkbox::Square => {
            ui_tick_box(c, b, ui_px(10.0), checked, ui_px(4.0));
            if checked {
                ui_icon(c, IconKind::Check, b, 255);
            }
        }
    }
    ui_text(
        c,
        FontFace::Regular,
        ui_text_size(),
        ui_small_size(),
        Rect { x: r.x + bs + ui_px(28.0), y: r.y, w: r.w - bs - ui_px(28.0), h: r.h ,
        },
        label,
        2,
        false,
        0,
    );
}

/// The lines ui_text gives a text at px in a room h high: max_lines, or as many as it holds, one at least.
fn text_lines(f: FontFace, px: f32, h: i32, max_lines: i32) -> i32 {
    let lh = font_ascent(f, px) + font_descent(f, px);
    max_lines.min((if lh > 0 { h / lh } else { 1 }).max(1))
}
/// Text that fits r, for labels a translation may make longer: on one line at px if it can; else
/// at the largest size down to min_px that holds it on one line (font_fit_px: Gothic's pixel face
/// has only whole steps, 44 px to 34 px being the one that counts); else on up to max_lines lines
/// at min_px, as many as r's height holds; only then cut short (which the overflow hook hears of).
/// Centered both ways, or left-aligned and centered vertically. Text that fits is drawn exactly as
/// font_draw_centered or font_draw_left draws it. Where a list's labels keep one size (theme.rs, LabelFit), a text that
/// two lines at px hold has those before it comes down.
pub fn ui_text(c: &mut Canvas, f: FontFace, mut px: f32, mut min_px: f32, r: Rect, text: &str, max_lines: i32, center: bool, gray: u8,
) {
    if min_px > px {
        min_px = px;
    }
    if font_measure(f, px, text) > r.w {
        let s = font_fit_px(f, px, min_px, text, r.w);
        if two_lines_at(f, px, r, text, max_lines) {
            font_draw_wrapped(c, f, px, r, text, 2, 0, center, gray);
            return;
        } else if s > 0.0 {
            px = s;
        } else {
            font_draw_wrapped(c, f, min_px, r, text, text_lines(f, min_px, r.h, max_lines), 0, center, gray);
            return;
        }
    }
    if center {
        font_draw_centered(c, f, px, r, text, gray);
    } else {
        font_draw_left(c, f, px, r, text, gray);
    }
}
/// Whether a text too long for one line at px takes a second at the same size rather than a size down: where no word of it
/// is cut, and r has two units free above the two and below them, so that they stand clear of a box's edge.
fn two_lines_at(f: FontFace, px: f32, r: Rect, text: &str, max_lines: i32) -> bool {
    match spec().label_fit {
        LabelFit::Each => false,
        LabelFit::Together => {
            text_lines(f, px, r.h - 4 * ui_unit(), max_lines) >= 2 && ui_wraps_whole(f, px, text, r.w) && font_label_px(f, px, text, r.w, 2) == px
        }
    }
}
/// Whether a label in face f at px goes on two lines w wide at most without breaking a word, as
/// font_draw_wrapped breaks it. Japanese breaks between its characters by rule: of a word with them, only the part
/// after its last one must stay whole, and a closing mark must not go alone on the second line ("中罫（余白なし" over
/// "）", which the lines break between any two of its characters).
pub fn ui_wraps_whole(f: FontFace, px: f32, label: &str, w: i32) -> bool {
    if let Some(last) = label.chars().last().filter(|&ch| "）」』】〕〉》、。".contains(ch)) {
        if font_measure(f, px, &label[..label.len() - last.len_utf8()]) <= w {
            return false;
        }
    }
    font_wrap_lines(f, px, label, w, None) <= 2
        && label.split(' ').all(|word| {
            let tail = word.char_indices().filter(|&(_, ch)| crate::font::cjk(ch as u32)).last().map_or(word, |(i, ch)| &word[i + ch.len_utf8()..]);
            font_measure(f, px, tail) <= w
        })
}
/// The same adaptive sizing for arbitrary notebook/folder names. Their final ellipsis is
/// intentional, as in font_draw_left_name, rather than a translation-fit error.
pub fn ui_text_name(c:&mut Canvas,f:FontFace,px:f32,min_px:f32,r:Rect,text:&str,max_lines:i32,gray:u8) {
    let min_px=min_px.min(px);
    let size=font_fit_px(f,px,min_px,text,r.w);
    if size<px && two_lines_at(f,px,r,text,max_lines) {font_draw_wrapped_name(c,f,px,r,text,2,gray);}
    else if size>0.0 {font_draw_left_name(c,f,size,r,text,gray);}
    else {
        let lh=(font_ascent(f,min_px)+font_descent(f,min_px)).max(1);
        font_draw_wrapped_name(c,f,min_px,r,text,max_lines.min((r.h/lh).max(1)),gray);
    }
}
/// The size, from px down to min_px, of the labels of choices side by side, each with the width it has: px, for each of
/// them to come down by itself, or where they keep one size the least that any of them needs.
pub fn ui_choices_px(f: FontFace, px: f32, min_px: f32, labels: &[(&str, i32)]) -> f32 {
    match spec().label_fit {
        LabelFit::Each => px,
        LabelFit::Together => labels.iter().map(|&(text, w)| font_fit_px(f, px, min_px, text, w)).fold(px, |least, s| if s > 0.0 { least.min(s) } else { min_px }),
    }
}

/// Over the text and the icon of a control that does nothing now when `off`, and the text and icon alone: `draw` draws
/// them in r, and what a theme without grays cuts of them (`ui_cut`) has what was there before.
pub fn ui_cut_over(c: &mut Canvas, r: Rect, off: bool, draw: impl FnOnce(&mut Canvas)) {
    match spec().grays {
        Grays::Cut if off => relief_cut_over(c, r, draw),
        Grays::Shown | Grays::Cut => draw(c),
    }
}

/// Whether a mark across a plot g at x is told from the plot's own line: always where the marks are gray; within two
/// units of the line it only thickens it.
pub fn ui_plot_marks(g: Rect, x: i32) -> bool {
    match spec().hair_rule {
        HairRule::Gray => true,
        HairRule::Dotted => x >= g.x + 2 * ui_unit() && x <= g.x + g.w - 3 * ui_unit(),
    }
}
/// The line round a plot g, t px wide, once more over its grid: a dotted rule lies on white, which takes a piece of the
/// line at each of its ends.
pub fn ui_plot_frame(c: &mut Canvas, g: Rect, t: i32) {
    match spec().hair_rule {
        HairRule::Gray => {}
        HairRule::Dotted => canvas_rect_outline(c, g, ui_stroke(t), 0),
    }
}

/// The part of a sample's place r (`ui_sample_edge`) that a sample larger than it may reach: a unit clear of the
/// control's own edge in a theme that draws no line round it.
pub fn ui_sample_room(r: Rect) -> Rect {
    match spec().grays {
        Grays::Shown => r,
        Grays::Cut => rect_inflate(r, -ui_unit()),
    }
}

/// A sheet's question in the slot r above its answers, where a theme's titles stand over a groove: the same, if it has
/// one line's room. False, and nothing drawn, in the others.
pub fn ui_sheet_question(c: &mut Canvas, r: Rect, text: &str) -> bool {
    let t = spec();
    match t.sheet_title {
        SheetTitle::Centred | SheetTitle::Left => false,
        SheetTitle::CentredEtched => {
            let px = font_fit_px(t.sheet_title_face, ui_title_size() * t.sheet_title_size, ui_title_size(), text, r.w);
            if px <= 0.0 {
                return false;
            }
            let y = r.y + r.h - relief_groove_h();
            font_draw_centered(c, t.sheet_title_face, px, Rect::new(r.x, r.y, r.w, y - r.y - ui_unit()), text, 0);
            relief_groove(c, r.x, r.x + r.w, y);
            true
        }
    }
}

/// The width a box needs for its text: the text at px with pad on each side, kept within
/// [min_w, max_w], for a chip or a button that grows with its label instead of cutting it.
pub fn ui_text_box_w(f: FontFace, px: f32, text: &str, pad: i32, min_w: i32, max_w: i32) -> i32 {
    clampi(font_measure(f, px, text) + 2 * pad, min_w, max_w)
}
/// The same for a chip h px tall with ends as round as it can be (ui_frame with radius h / 2):
/// the text keeps clear of Gothic's pointed ends, which are h / 2 deep.
pub fn ui_chip_w(f: FontFace, px: f32, text: &str, h: i32, min_w: i32, max_w: i32) -> i32 {
    // Gothic's ends are points as deep as half the chip (ui_frame's cut corners): the text keeps
    // all but 7 px of that from each tip. Classic's round ends leave the text room closer in.
    let pad = match spec().corners {
        Corners::Cut => h / 2 - ui_px(7.0),
        Corners::Round | Corners::Square => ui_px(24.0),
    };
    ui_text_box_w(f, px, text, pad, min_w, max_w)
}
/// A notebook's or folder's name as the screens show it: name itself, a letter no font has as a box
/// (2.1.0-beta.2), else without the characters that show nothing (font_drawable_copy: a control or
/// format character, a combining mark no font has), and Untitled when no letter is left ("Untitled 2"
/// for a name of zero-width characters and its " 2"). The name stays whole in the files. Returns name
/// or buf (cap bytes).
pub fn ui_name_label<'a>(name: &'a str, buf: &'a mut String, cap: usize) -> &'a str {
    if cap == 0 || font_drawable_copy(name, buf, cap) == 0 {
        return name;
    }
    for &p in buf.as_bytes() {
        if p >= 0x80 || ((p | 0x20) as u32).wrapping_sub('a' as u32) < 26 {
            return buf.as_str(); // a letter is left
        }
    }
    let mut rest = String::new();
    strlcpy_q(&mut rest, buf, 256);
    csnprintf!(buf, cap, "%s%s%s", tr("Untitled"), if rest.is_empty() { "" } else { " " }, &rest);
    buf.as_str()
}

/// How far a finger's tap may roll where it has no button to stay on (a link on the page, the clock's
/// corner): a fingertip pressed firmly on glass rolls a few millimetres.
pub const TAP_SLOP_MM: f32 = 5.0;

/// How long a finger (or the nib) is held still on a control before the hold offers that control's choices
/// (DESIGN.md, One hold): a link's card, the finger lasso and a paste, the toolbar's and the Pages view's +
/// (the count pad), a tile's card, a Links bar row's card, a Buttons or Gestures row, a package's PRESS (kithost.rs
/// KitPointer), a saved pen in the tool picker (its Rename and Delete, 2.4). Every touch hold reads this one constant, so none can drift from the others (rust/tests/test_ui.rs
/// checks the sites). Not a touch hold, so not this: the pen dwell for shapes (a setting), the pen button's 1200
/// ms, the power key's 4 s and the keyboard's repeat.
pub const HOLD_MS: u32 = 600;

/// Tap tracking shared by screens: a press that starts and ends in the same rect is a tap, however
/// the fingertip rolled between (moved, past the slop, is for drags and holds). Long press = held
/// HOLD_MS without moving.
#[derive(Clone, Copy, Debug, Default)]
pub struct Press {
    pub down: bool,
    pub x0: f32,
    pub y0: f32,
    pub x: f32,
    pub y: f32,
    pub t0: u32,
    pub moved: bool,
}
pub fn press_begin(p: &mut Press, x: f32, y: f32, t: u32) {
    *p = Press { down: true, x0: x, y0: y, x, y, t0: t, moved: false ,
    };
}
/// marks moved beyond slop (ui_px(30))
pub fn press_move(p: &mut Press, x: f32, y: f32) {
    p.x = x;
    p.y = y;
    let s = ui_px(30.0) as f32;
    if (x - p.x0).abs() > s || (y - p.y0).abs() > s {
        p.moved = true;
    }
}
/// call at release (after press_move to the release's place: a cancelled touch's is off the screen,
/// never a tap)
pub fn press_is_tap(p: &Press, r: Rect) -> bool {
    rect_contains(r, p.x0 as i32, p.y0 as i32) && rect_contains(r, p.x as i32, p.y as i32)
}

/// One finger swiped across a paged list, as a notebook's page reads it (2.4, issue #440: the Library's cards and
/// Files' rows). The stroke is fingershape.rs's (fs_begin at the landing, fs_add per move, fs_finish at the lift), so
/// a swipe here passes the notebook's own gates: FS_GATES' swipe_mm10 (30 mm from landing to lift), swipe_ms (within
/// 600 ms) and swipe_tan_x10000 (within 30 degrees of the axis), after its frame count, size and straightness
/// checks. A tap, a hold or a slow drag never becomes one. Only a finger arms it: a pen contact, a palm-sized contact
/// (TOUCH_F_BROAD) and the off-screen cancel (a second finger came, or the pen) end it with nothing. Screens keep one
/// beside their Press and ask it at every contact event.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageSwipe {
    fs: FsStroke,
    on: bool,
}

impl PageSwipe {
    /// A contact came down: the swipe starts when `armed` (the screen's list is under it, and swipes act there) and
    /// the contact is a finger; anything else leaves it off until the next landing.
    pub fn down(&mut self, ev: &InEvent, dpi: f32, armed: bool) {
        self.on = armed && ev.type_ == InType::TouchDown;
        if !self.on {
            fs_abort(&mut self.fs);
            return;
        }
        let px100 = (dpi / 25.4 * 100.0).round() as i32;
        fs_begin(&mut self.fs, ev.x.round_ties_even() as i32, ev.y.round_ties_even() as i32, in_sample_ms(ev), px100);
        if ev.value & TOUCH_F_BROAD != 0 {
            fs_kill(&mut self.fs, FsReason::Broad);
        }
    }

    /// A contact moved or lifted: the direction a finger swiped, at its lift, when the stroke was a swipe. A pen
    /// event or the off-screen cancel ends the stroke with nothing.
    pub fn track(&mut self, ev: &InEvent) -> Option<FsSwipe> {
        if !self.on {
            return None;
        }
        if touch_cancelled(ev) || !matches!(ev.type_, InType::TouchMove | InType::TouchUp) {
            self.cancel();
            return None;
        }
        let t = in_sample_ms(ev);
        if ev.type_ == InType::TouchMove {
            fs_add(&mut self.fs, ev.x.round_ties_even() as i32, ev.y.round_ties_even() as i32, t, ev.value & TOUCH_F_BROAD != 0);
            return None;
        }
        // (the lift repeats the last move's place, touchgest.rs: like the notebook's, the stroke ends there unadded)
        self.on = false;
        let mut sample = FsSample::default();
        match fs_finish(&mut self.fs, t, FsMode::Runtime, &mut sample) {
            FsLift::Swipe(dir) => Some(dir),
            _ => None,
        }
    }

    /// The screen under the finger changed (or took the contact for itself): the stroke ends with nothing.
    pub fn cancel(&mut self) {
        self.on = false;
        fs_abort(&mut self.fs);
    }
}

/// Hit regions registered while drawing; screens dispatch taps through them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    pub r: Rect,
    pub id: i32,
    pub arg: i32,
}
/// The C's Hit h[128] and n: at most HIT_MAX hits, the rest ignored.
#[derive(Clone, Debug, Default)]
pub struct HitList {
    pub h: Vec<Hit>,
}
pub const HIT_MAX: usize = 128;
#[inline]
pub fn hits_clear(l: &mut HitList) {
    l.h.clear();
}
#[inline]
pub fn hits_add(l: &mut HitList, r: Rect, id: i32, arg: i32) {
    if l.h.len() < HIT_MAX {
        l.h.push(Hit { r, id, arg });
    }
}
/// Topmost (last added) hit containing the point, or None.
#[inline]
pub fn hits_find(l: &HitList, x: f32, y: f32) -> Option<&Hit> {
    l.h.iter().rev().find(|h| rect_contains(h.r, x as i32, y as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up(dpi: f32) {
        ui_init(dpi);
        assert_eq!(font_init(), 0);
    }

    #[test]
    fn sizes_follow_the_dpi() {
        ui_init(150.0);
        assert_eq!(ui_px(100.0), 50);
        assert_eq!(ui_px(3.0), 2); // 1.5 rounds to even
        assert_eq!(ui_px(5.0), 2); // 2.5 too
        assert_eq!(ui_text_size(), 22.0);
        assert_eq!(ui_title_size(), 32.0);
        assert_eq!(ui_small_size(), 17.0);
        // a dpi the panel could not have is taken as 300
        ui_init(30.0);
        assert_eq!(ui_px(100.0), 100);
        ui_init(300.0);
        assert_eq!(ui_text_size(), 44.0);
    }

    #[test]
    fn the_theme_switches_the_fonts() {
        up(300.0);
        // (ui_theme starts out Gothic and the fonts Classic, as in the C: the fonts take the theme
        // when ui_set_theme first runs, which the app does at startup)
        let width = || font_measure(FontFace::Regular, 44.0, "Notebook");
        ui_set_theme(UiTheme::Gothic);
        let gothic = width();
        ui_set_theme(UiTheme::Classic);
        assert_eq!(ui_theme(), UiTheme::Classic);
        assert_ne!(width(), gothic);
        ui_set_theme(UiTheme::Gothic);
        assert_eq!(width(), gothic);
    }

    #[test]
    fn a_tool_has_its_icon() {
        assert_eq!(ui_tool_icon(0), IconKind::Pencil);
        assert_eq!(ui_tool_icon(3), IconKind::Eraser);
        assert_eq!(ui_tool_icon(9), IconKind::Calligraphy);
        assert_eq!(ui_tool_icon(10), IconKind::InkPen);
        assert_eq!(ui_tool_icon(11), IconKind::Spray);
        assert_eq!(ui_tool_icon(12), IconKind::Shader);
        assert_eq!(ui_tool_icon(13), IconKind::Pencil);
        assert_eq!(ui_tool_icon(-1), IconKind::Pencil);
        assert_eq!(K_ICON_CP[IconKind::None as usize], 0);
        assert!(K_ICON_CP[1..].iter().all(|&cp| cp != 0));
    }

    // The Custom layout builder's block chooser (#493): every block's chip draws a glyph of its own (the Month chip
    // once drew the Schedule chip's clock), and the planner rows' calendar is no clock.
    #[test]
    fn every_layout_block_chip_has_a_glyph_of_its_own() {
        let cps: Vec<u32> = crate::layout::lyt_blocks().iter().filter(|b| b.icon != IconKind::None).map(|b| K_ICON_CP[b.icon as usize]).collect();
        for (i, a) in cps.iter().enumerate() {
            assert!(!cps[i + 1..].contains(a), "two blocks draw U+{a:X}");
        }
        assert_ne!(K_ICON_CP[IconKind::Calendar as usize], K_ICON_CP[IconKind::Clock as usize]);
    }

    #[test]
    fn a_slider_snaps_and_follows_a_drag() {
        up(300.0);
        let mut s = Slider { min: 0.0, max: 10.0, step: 1.0, value: 3.0, label: "Size", unit: "mm", ..Default::default() };
        ui_slider_layout(&mut s, Rect { x: 0, y: 0, w: 1000, h: 90 ,
            },
        );
        assert_eq!(s.r, Rect { x: 0, y: 0, w: 1000, h: 90 });
        assert_eq!(s.track, Rect { x: 420 + 26, y: 45 - 5, w: 1000 - 420 - 52, h: 10 });
        let mid = s.track.x as f32 + s.track.w as f32 * 0.52;
        assert!(ui_slider_set_from_x(&mut s, mid));
        assert_eq!(s.value, 5.0);
        // the same place again changes nothing
        assert!(!ui_slider_set_from_x(&mut s, mid));
        assert!(ui_slider_set_from_x(&mut s, -50.0));
        assert_eq!(s.value, 0.0);
        assert!(ui_slider_set_from_x(&mut s, 5000.0));
        assert_eq!(s.value, 10.0);

        // a drag inside the knob's band tracks the pointer; after a hold, far above it, slowly
        let mut d = SliderDrag::default();
        ui_slider_drag_begin(&s, &mut d, mid, 1000);
        assert_eq!((d.x, d.value, d.started, d.held), (mid, 10.0, 1000, false));
        let cy = s.track.y as f32 + 5.0;
        let (tx, tw) = (s.track.x as f32, s.track.w as f32);
        assert!(ui_slider_drag_to(&mut s, &mut d, tx, cy, 1100));
        assert_eq!(s.value, 0.0);
        assert!(!d.held);
        let x0 = tx + 100.0;
        ui_slider_drag_to(&mut s, &mut d, x0, cy - 400.0, 1400);
        assert!(d.held);
        let before = s.value;
        ui_slider_drag_to(&mut s, &mut d, x0 + 200.0, cy - 400.0, 1500);
        assert!(s.value >= before && s.value < before + 1.0);
        // a hold below the band's edge tracks it again
        ui_slider_drag_to(&mut s, &mut d, tx + tw, cy, 1600);
        assert_eq!(s.value, 10.0);
    }

    #[test]
    fn a_slider_without_text_shows_its_value() {
        up(300.0);
        ui_set_theme(UiTheme::Classic);
        let mut s = Slider { min: 0.0, max: 1.0, step: 0.0, value: 0.25, label: "Opacity", unit: "", ..Default::default() };
        ui_slider_layout(&mut s, Rect { x: 0, y: 0, w: 900, h: 90 ,
            },
        );
        let mut a = Canvas::default();
        canvas_init(&mut a, 900, 90);
        ui_slider_draw(&mut a, &s, None);
        let mut b = Canvas::default();
        canvas_init(&mut b, 900, 90);
        ui_slider_draw(&mut b, &s, Some("0.25"));
        assert_eq!(a.px, b.px);
        s.unit = "mm";
        let mut c = Canvas::default();
        canvas_init(&mut c, 900, 90);
        ui_slider_draw(&mut c, &s, Some("0.25 mm"));
        ui_slider_draw(&mut b, &s, None);
        assert_eq!(b.px, c.px);
    }

    #[test]
    fn a_press_is_a_tap_while_it_stays_in_its_rect() {
        ui_init(300.0);
        let mut p = Press::default();
        press_begin(&mut p, 100.0, 100.0, 7);
        assert!(p.down && !p.moved && p.t0 == 7);
        let r = Rect { x: 50, y: 50, w: 100, h: 100 ,
        };
        press_move(&mut p, 120.0, 90.0);
        assert!(!p.moved);
        assert!(press_is_tap(&p, r));
        // rolled past the slop, still in the rect where it began: moved (no tap for a drag), a tap
        press_move(&mut p, 149.0, 149.0);
        assert!(p.moved);
        assert!(press_is_tap(&p, r));
        // released outside the rect, or cancelled (off the screen), it is not a tap
        press_begin(&mut p, 100.0, 100.0, 8);
        press_move(&mut p, 100.0, 160.0);
        assert!(!press_is_tap(&p, r));
        press_begin(&mut p, 100.0, 100.0, 9);
        press_move(&mut p, -10000.0, -10000.0);
        assert!(!press_is_tap(&p, r));
    }

    #[test]
    fn hits_find_the_topmost_and_stop_at_128() {
        let mut l = HitList::default();
        hits_add(&mut l, Rect { x: 0, y: 0, w: 100, h: 100 ,
            }, 1, 10,
        );
        hits_add(&mut l, Rect { x: 50, y: 50, w: 100, h: 100 ,
            }, 2, 20,
        );
        assert_eq!(hits_find(&l, 60.5, 60.5).map(|h| h.id), Some(2));
        assert_eq!(hits_find(&l, 10.0, 10.0).map(|h| (h.id, h.arg)), Some((1, 10)));
        assert!(hits_find(&l, 200.0, 10.0).is_none());
        assert!(hits_find(&l, -0.5, 10.0).map(|h| h.id) == Some(1)); // (int)-0.5 is 0, as in the C
        for i in 0..200 {
            hits_add(&mut l, Rect { x: 0, y: 0, w: 1, h: 1 ,
                }, i, 0,
            );
        }
        assert_eq!(l.h.len(), HIT_MAX);
        hits_clear(&mut l);
        assert!(l.h.is_empty());
    }

    #[test]
    fn a_toast_grows_a_line_when_it_must() {
        up(300.0);
        ui_set_theme(UiTheme::Classic);
        let screen = Rect { x: 0, y: 0, w: 700, h: 900 ,
        };
        let short = ui_toast_rect(screen, "Saved");
        assert_eq!(short.h, ui_px(110.0));
        assert_eq!(short.y + short.h, 900 - ui_px(120.0));
        assert_eq!(short.x, (700 - short.w) / 2);
        let two = ui_toast_rect(screen, "A rather long message that will need two lines to be shown on this screen",
        );
        assert!(two.h > short.h);
        assert!(two.w <= 700 - ui_px(60.0));
        assert_eq!(ui_toast_room(screen), 700 - ui_px(60.0) - 2 * ui_px(30.0));
        let mut c = Canvas::default();
        canvas_init(&mut c, 700, 900);
        ui_toast(&mut c, screen, "Saved");
        assert_eq!(c.px[((short.y + short.h / 2) * c.stride + short.x + 5) as usize], 0);
        assert_eq!(c.px[0], 255);
    }

    #[test]
    fn a_sheet_returns_the_room_inside_its_card() {
        up(300.0);
        for theme in UiTheme::ALL {
            ui_set_theme(theme);
            let card = Rect { x: 50, y: 60, w: 600, h: 500 ,
            };
            let mut c = Canvas::default();
            canvas_init(&mut c, 700, 650);
            let with = ui_sheet(&mut c, card, "Settings");
            let without = ui_sheet(&mut c, card, "");
            assert!(rect_contains_rect(card, with) && rect_contains_rect(card, without));
            assert!(with.h < without.h && with.y > without.y);
        }
    }

    #[test]
    fn button_labels_shrink_then_wrap() {
        up(300.0);
        ui_set_theme(UiTheme::Classic);
        let r = Rect { x: 0, y: 0, w: 200, h: 140 ,
        };
        let own = ui_button_text_px(r, "Save", ButtonStyle::Plain);
        assert_eq!(own, ui_text_size().min((140 - 2 * ui_px(8.0)) as f32 * 0.6));
        let long = ui_button_text_px(r, "A label that is far too long to fit this button", ButtonStyle::Plain,
        );
        assert_eq!(long, ui_small_size().min(own));
        assert_eq!(ui_button_text_px(r, "", ButtonStyle::Plain), 0.0);
        assert_eq!(ui_button_need_w(140, IconKind::None, "", ButtonStyle::Plain), 0);
        let need = ui_button_need_w(140, IconKind::None, "Save", ButtonStyle::Plain);
        assert_eq!(need, font_measure(FontFace::Caps, own, "Save") + 2 * ui_px(8.0));
        // the Classic frame does not carve; the Gothic one does, and keeps the label further in
        ui_set_theme(UiTheme::Gothic);
        assert!(ui_button_need_w(140, IconKind::None, "Save", ButtonStyle::Plain) > 0);
        assert!(carved(ui_px(90.0), ui_px(90.0)));
        assert!(!carved(ui_px(89.0), ui_px(200.0)));
    }

    #[test]
    fn text_boxes_and_names() {
        up(300.0);
        ui_set_theme(UiTheme::Classic);
        let w = font_measure(FontFace::Bold, 34.0, "Hello");
        assert_eq!(ui_text_box_w(FontFace::Bold, 34.0, "Hello", 10, 0, 1000), w + 20);
        assert_eq!(ui_text_box_w(FontFace::Bold, 34.0, "Hello", 10, 500, 1000), 500);
        assert_eq!(ui_text_box_w(FontFace::Bold, 34.0, "Hello", 10, 0, 50), 50);
        assert_eq!(ui_chip_w(FontFace::Bold, 34.0, "Hello", 80, 0, 1000), w + 2 * ui_px(24.0));
        ui_set_theme(UiTheme::Gothic);
        let w = font_measure(FontFace::Bold, 34.0, "Hello");
        assert_eq!(ui_chip_w(FontFace::Bold, 34.0, "Hello", 80, 0, 1000), w + 2 * (40 - ui_px(7.0)));
        // a name the fonts draw whole is the name itself
        let mut buf = String::new();
        assert_eq!(ui_name_label("Notebook 3", &mut buf, 64), "Notebook 3");
        assert_eq!(ui_name_label("Notebook", &mut buf, 0), "Notebook");
    }

    // A list fits whole at a comfortable height, then shortens its rows, then pages: any number of
    // items gets the same row design, and no row ever leaves the area.
    #[test]
    fn a_list_fits_shortens_then_pages() {
        ui_init(300.0);
        let area = Rect { x: 40, y: 100, w: 1000, h: 1200 };
        let few = ui_row_page(area, 4, 0, 118, 90);
        assert_eq!((few.pages, few.rows.len(), few.first, few.page), (1, 4, 0, 0));
        assert_eq!(few.rows[0].h, 118);
        assert!(rect_is_empty(few.prev) && rect_is_empty(few.next));

        let many = ui_row_page(area, 60, 0, 118, 90);
        let per = many.rows.len();
        assert!(per > 0);
        assert_eq!(many.pages, 60usize.div_ceil(per) as i32);
        assert!(many.pages > 1 && !rect_is_empty(many.prev) && !rect_is_empty(many.next));
        for r in &many.rows {
            assert!(r.h >= 90 && r.y >= area.y && r.y + r.h <= area.y + area.h);
        }
        // every page shows its own slice: each item once, and the last page holds what is left
        let mut seen = 0;
        for p in 0..many.pages {
            let page = ui_row_page(area, 60, p, 118, 90);
            assert_eq!(page.page, p);
            assert_eq!(page.first, seen);
            seen += page.rows.len();
            for r in &page.rows {
                assert!(r.y + r.h <= area.y + area.h);
            }
        }
        assert_eq!(seen, 60);
        // a page past the last is the last, never a blank page
        let last = ui_row_page(area, 60, many.pages + 3, 118, 90);
        assert_eq!(last.page, many.pages - 1);
        assert_eq!(last.first + last.rows.len(), 60);
        // and no items at all is one empty page, not a division by zero
        let none = ui_row_page(area, 0, 0, 118, 90);
        assert_eq!((none.pages, none.rows.len()), (1, 0));
    }
}
