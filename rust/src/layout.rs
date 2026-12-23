//! layout.rs: the Custom layout model (#493; docs/FORMAT.md, Page layouts). A layout composes a page from regions,
//! each a block (a paper, a heading, a checklist, a month...) or a split of regions, and is described as
//! `grimoire-layout 1` text: here its types, the block registry, the parser and the canonical writer, the content
//! key, the one-line recipe, a page's bindings and the tokens they fill in, the names baked in the language in use,
//! the edits the builder makes, and the geometry every page size solves it to (integer math only, so every target
//! draws the same pixels). Drawing is layoutdraw.rs's, storage layoutstore.rs's, the builder layoutbuild.rs's.
//!
//! Every description comes from somewhere untrusted (USB, Files, the share page, a copied page's chunk): the parser
//! caps everything (64 KiB, 512-byte lines, 2,048 lines, 256 nodes, 12 levels, 32 keys a node), walks the tree with
//! explicit stacks, and refuses a file whole rather than guess. What it does not know (a newer block's word, a key,
//! a node no known key reaches) it keeps, and the writer writes it back.
//!
//! Growing it: a new block is one LytBlockDef appended to BLOCKS here (its word, label, icon, parameters and
//! comfortable minimum) and its draw arm in layoutdraw.rs. The builder's chooser and inspector, the recipe and the
//! probes are made from the registry. The table is append-only: a word, and a parameter's key within it, never
//! changes meaning (a new meaning takes a new key).

use crate::prelude::*;

pub const LYT_HEADER: &str = "grimoire-layout";
pub const LYT_MAJOR: u32 = 1;
pub const LYT_FILE_MAX: usize = 65_536;
pub const LYT_LINE_MAX: usize = 512;
pub const LYT_LINES_MAX: usize = 2_048;
pub const LYT_NODES_MAX: usize = 256;
pub const LYT_ID_MAX: u16 = 512;
pub const LYT_DEPTH_MAX: usize = 12;
pub const LYT_KEYS_MAX: usize = 32;
pub const LYT_TEXT_MAX: usize = 95;
pub const LYT_VARS_MAX: usize = 4_096;
pub const LYT_REPEAT_MAX: u32 = 62;
pub const LYT_CELLS_MAX: usize = 1_024;
/// a key, head or node ("n.<id>.<key>"), at most this many bytes
pub const LYT_KEY_MAX: usize = 63;
/// a value, at most this many bytes (and its whole line at most LYT_LINE_MAX)
pub const LYT_VALUE_MAX: usize = 511;
/// the largest fixed size a split's kid may have, hundredths of a mm (1 m)
pub const LYT_SIZE_MM_MAX: u32 = 100_000;
/// the largest share weight
pub const LYT_SHARE_MAX: u32 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytAxis {
    Down,
    Across,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytSize {
    /// hundredths of a mm
    Mm(u32),
    /// weight 1..=10000
    Share(u32),
    Auto,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytNode {
    pub id: u16,
    /// "down", "across", "repeat" or a block word (known or not)
    pub word: String,
    pub kids: Vec<u16>,
    pub sizes: Vec<LytSize>,
    /// every other key after "n.<id>.", sorted bytewise (unknown ones kept)
    pub params: Vec<(String, String)>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytDoc {
    pub major: u32,
    /// head keys except root, sorted bytewise (unknown ones kept)
    pub head: Vec<(String, String)>,
    pub root: u16,
    /// ascending id
    pub nodes: Vec<LytNode>,
}
/// Why a description was refused. Line numbers are 1-based (0 where there is no line: lyt_check of a description
/// built in memory).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytErr {
    /// line 1 is not `grimoire-layout <major>`
    Header,
    /// a major this build does not read
    Major(u32),
    /// past LYT_FILE_MAX
    TooBig,
    /// a line too long, not `key=value`, a malformed key or node id
    Line(u32),
    /// a NUL, invalid UTF-8 or a stray CR on this line, or a value that cannot be written
    Text(u32),
    /// a key given twice (this line has the second)
    Duplicate(u32),
    /// this node's structure is broken (no word, bad kids or sizes, a kid that does not exist, a known block with
    /// kids, a split with none, a repeat without exactly one)
    Node(u16),
    /// the tree's rules: no root, a node with two parents, a parent of the root, a cycle
    Tree,
    /// a cap: lines, nodes, keys a node, levels
    Caps,
    /// made by a newer Grimoire (not refused by the parser: lyt_newer)
    Newer,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytVars {
    pub pairs: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug)]
pub enum LytParamType {
    Int { min: i32, max: i32, step: i32 },
    /// hundredths of a mm
    Mm { min: u32, max: u32, step: u32 },
    /// (value written, label msgid in context "layout choice")
    Choice(&'static [(&'static str, &'static str)]),
    Text,
    Paper,
    Switch,
}
#[derive(Clone, Copy, Debug)]
pub struct LytParamDef {
    pub key: &'static str,
    /// msgid, context "layout param"
    pub label: &'static str,
    pub ty: LytParamType,
    pub default: &'static str,
}
#[derive(Clone, Copy, Debug)]
pub struct LytBlockDef {
    pub word: &'static str,
    /// msgid, context "layout block"
    pub label: &'static str,
    pub icon: IconKind,
    pub params: &'static [LytParamDef],
    /// comfortable minimum, hundredths of a mm
    pub min_w: u32,
    pub min_h: u32,
    /// meaningful mostly in a planner (tabs, index): the chooser lists it last
    pub planner: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LytBox {
    pub node: u16,
    pub rect: Rect,
    /// rect less frame, pad and caption strip (the caption's strip is the 6 mm above content.y)
    pub content: Rect,
    /// 1-based cell of the nearest enclosing repeat, 0 outside one
    pub cell: u16,
    /// the cell's date in a dated repeat, else the page's
    pub date: Option<CivilDate>,
    /// the root's box is 0
    pub depth: u8,
}
/// Between kids `index` and `index + 1` of split `parent` (logical order: mirroring changes where, not which). A
/// Down split's divider is a horizontal line at y = at from x = from to x = to; an Across split's a vertical one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LytDivider {
    pub parent: u16,
    pub index: u16,
    pub axis: LytAxis,
    pub at: i32,
    pub from: i32,
    pub to: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytGeom {
    pub page: Rect,
    pub boxes: Vec<LytBox>,
    pub dividers: Vec<LytDivider>,
    pub cramped: Vec<u16>,
}

// ---- the registry ----

const fn par(key: &'static str, label: &'static str, ty: LytParamType, default: &'static str) -> LytParamDef {
    LytParamDef { key, label, ty, default }
}

// The chips of a choice parameter: (the value written, its label's msgid in context "layout choice"). Each table's
// note sits right above its first label (xgettext keeps a note only there).
const CH_FIT: &[(&str, &str)] = &[
    // TRANSLATORS: how an embedded paper fills its region in a Custom layout: its lines stretched over the whole
    // region, or drawn as on a page of its own (chips in the Custom layout sheet's inspector, about 280 px at 34 px;
    // a longer one takes two lines).
    ("fill", nc_("layout choice", "Fill")),
    ("page", nc_("layout choice", "As a page")),
];
const CH_WEIGHT: &[(&str, &str)] = &[
    // TRANSLATORS: the weight of an embedded paper's lines in a Custom layout (chips, about 280 px at 34 px).
    ("normal", nc_("layout choice", "Normal")),
    ("strong", nc_("layout choice", "Strong")),
];
const CH_SIZE: &[(&str, &str)] = &[
    // TRANSLATORS: the size of a Custom layout heading's text (chips, about 280 px at 34 px).
    ("s", nc_("layout choice", "Small")),
    ("m", nc_("layout choice", "Medium")),
    ("l", nc_("layout choice", "Large")),
];
const CH_ALIGN: &[(&str, &str)] = &[
    // TRANSLATORS: where a Custom layout heading's text sits across its region (chips, about 280 px at 34 px).
    ("left", nc_("layout choice", "Left")),
    ("center", nc_("layout choice", "Center")),
    ("right", nc_("layout choice", "Right")),
];
const CH_LINK: &[(&str, &str)] = &[
    // TRANSLATORS: what a Custom layout heading links to when it is tapped with a finger in a planner: nothing, or
    // the page of its date's week, month or year (chips, about 280 px at 34 px).
    ("none", nc_("layout choice", "None")),
    ("week", nc_("layout choice", "Week")),
    ("month", nc_("layout choice", "Month")),
    ("year", nc_("layout choice", "Year")),
];
const CH_BOX: &[(&str, &str)] = &[
    // TRANSLATORS: the box before each of a Custom layout checklist's rows: a square, a circle or none (chips,
    // about 280 px at 34 px).
    ("square", nc_("layout choice", "Square")),
    ("round", nc_("layout choice", "Round")),
    ("none", nc_("layout choice", "None")),
];
const CH_STEP: &[(&str, &str)] = &[
    // TRANSLATORS: a Custom layout schedule's rows: one an hour, or every 30 or 15 minutes (chips, about 280 px at
    // 34 px).
    ("60", nc_("layout choice", "60 min")),
    ("30", nc_("layout choice", "30 min")),
    ("15", nc_("layout choice", "15 min")),
];
const CH_CLOCK: &[(&str, &str)] = &[
    // TRANSLATORS: a Custom layout schedule's hours, on the 24-hour clock (14) or the 12-hour one (2 pm) (chips,
    // about 280 px at 34 px).
    ("24", nc_("layout choice", "24-hour")),
    ("12", nc_("layout choice", "12-hour")),
];
const CH_SIDE: &[(&str, &str)] = &[
    // TRANSLATORS: the side of a Custom layout schedule its hours are printed on (chips, about 280 px at 34 px).
    ("left", nc_("layout choice", "Left")),
    ("right", nc_("layout choice", "Right")),
];
const CH_TRACK: &[(&str, &str)] = &[
    // TRANSLATORS: a Custom layout habit tracker's columns: the days of the page's month (1 to 31), the days of the
    // week (Monday to Sunday), or numbered columns (1 to the count) (chips, about 280 px at 34 px; two lines are
    // fine).
    ("days", nc_("layout choice", "Days of the month")),
    ("week", nc_("layout choice", "Days of the week")),
    ("count", nc_("layout choice", "Numbered")),
];
const CH_MARK: &[(&str, &str)] = &[
    // TRANSLATORS: the mark in each of a Custom layout habit tracker's cells: a square or a circle (chips, about
    // 280 px at 34 px).
    ("square", nc_("layout choice", "Square")),
    ("circle", nc_("layout choice", "Circle")),
];
const CH_TABS: &[(&str, &str)] = &[
    // TRANSLATORS: the tabs a Custom layout's Tabs block shows: one a month, or the page's own year, month and week
    // (chips, about 280 px at 34 px; two lines are fine).
    ("months", nc_("layout choice", "Months")),
    ("path", nc_("layout choice", "Year, month, week")),
];
const CH_FRAME: &[(&str, &str)] = &[
    // TRANSLATORS: a Custom layout region's frame: none, a thin line, a heavy one, two thin lines, a dashed line,
    // corners only, or corners with a small ring in each (chips, about 280 px at 34 px).
    ("none", nc_("layout choice", "None")),
    ("thin", nc_("layout choice", "Thin")),
    ("heavy", nc_("layout choice", "Heavy")),
    ("double", nc_("layout choice", "Double")),
    ("dashed", nc_("layout choice", "Dashed")),
    ("corners", nc_("layout choice", "Corners")),
    ("ornate", nc_("layout choice", "Ornate")),
];
const CH_EACH: &[(&str, &str)] = &[
    // TRANSLATORS: what each cell of a Custom layout's repeated region stands for: nothing, or a day, a week or a
    // month (dated pages print each cell's date) (chips, about 280 px at 34 px).
    ("none", nc_("layout choice", "None")),
    ("day", nc_("layout choice", "Day")),
    ("week", nc_("layout choice", "Week")),
    ("month", nc_("layout choice", "Month")),
];
const CH_FROM: &[(&str, &str)] = &[
    // TRANSLATORS: the span the dated cells of a Custom layout's repeated region cover: none (counted from the
    // page's date), or the page's week, month or year (chips, about 280 px at 34 px).
    ("none", nc_("layout choice", "None")),
    ("week", nc_("layout choice", "Week")),
    ("month", nc_("layout choice", "Month")),
    ("year", nc_("layout choice", "Year")),
];

const SW: LytParamType = LytParamType::Switch;
const fn int(min: i32, max: i32) -> LytParamType {
    LytParamType::Int { min, max, step: 1 }
}
const fn mm(min: u32, max: u32, step: u32) -> LytParamType {
    LytParamType::Mm { min, max, step }
}

// The parameters of each block, each label a msgid in context "layout param": the names of a region's settings,
// beside their steppers, chips and switches in the Custom layout sheet's inspector.
const P_PAPER: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a Custom layout region holding a paper: which paper, how it fills the region, its
    // lines' spacing, a margin line, its lines' weight (beside their controls in the Custom layout sheet's
    // inspector, one line of about 420 px at 34 px).
    par("kind", nc_("layout param", "Paper"), LytParamType::Paper, "10"),
    par("fit", nc_("layout param", "Fit"), LytParamType::Choice(CH_FIT), "fill"),
    // (0: the paper's own spacing; a value out of range reads as the default)
    par("pitch", nc_("layout param", "Spacing"), mm(300, 1500, 50), "0"),
    par("margin", nc_("layout param", "Margin"), SW, "0"),
    par("weight", nc_("layout param", "Line weight"), LytParamType::Choice(CH_WEIGHT), "normal"),
];
const P_HEADING: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a Custom layout heading: its text (dates fill in), size, alignment, a line to write
    // on, a rule under it, arrows to the previous and next day, week or month, and what it links to (one line of about
    // 420 px at 34 px each).
    par("text", nc_("layout param", "Text"), LytParamType::Text, "{date}"),
    par("size", nc_("layout param", "Size"), LytParamType::Choice(CH_SIZE), "m"),
    par("align", nc_("layout param", "Align"), LytParamType::Choice(CH_ALIGN), "left"),
    par("line", nc_("layout param", "Write-in line"), SW, "0"),
    par("rule", nc_("layout param", "Rule under"), SW, "0"),
    par("arrows", nc_("layout param", "Arrows"), SW, "0"),
    par("link", nc_("layout param", "Links to"), LytParamType::Choice(CH_LINK), "none"),
];
const P_CHECKLIST: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a Custom layout checklist: how many rows (0 fits as many as there is room for),
    // their height, the box before each, numbered rows, one or two columns (one line of about 420 px at 34 px each).
    par("rows", nc_("layout param", "Rows"), int(0, 60), "0"),
    par("pitch", nc_("layout param", "Row height"), mm(500, 1500, 50), "700"),
    par("box", nc_("layout param", "Box"), LytParamType::Choice(CH_BOX), "square"),
    par("num", nc_("layout param", "Numbers"), SW, "0"),
    par("cols", nc_("layout param", "Columns"), int(1, 2), "1"),
];
const P_SCHEDULE: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a Custom layout schedule: its first and last hour, the minutes a row stands for, the
    // clock its hours are printed on and the side they are printed on (one line of about 420 px at 34 px each).
    par("from", nc_("layout param", "From"), int(0, 23), "7"),
    par("to", nc_("layout param", "To"), int(1, 24), "21"),
    par("step", nc_("layout param", "Step"), LytParamType::Choice(CH_STEP), "30"),
    par("clock", nc_("layout param", "Clock"), LytParamType::Choice(CH_CLOCK), "24"),
    par("labels", nc_("layout param", "Labels"), LytParamType::Choice(CH_SIDE), "left"),
];
const P_MONTH: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a Custom layout month calendar: the month's name over it, week numbers beside it,
    // which month (the page's own, the one before or after) and whether its days link to their pages in a planner (one
    // line of about 420 px at 34 px each).
    par("title", nc_("layout param", "Title"), SW, "1"),
    par("weeknum", nc_("layout param", "Week numbers"), SW, "1"),
    // (-1, 0, 1: the month before the page's, its own, the month after)
    par("offset", nc_("layout param", "Month"), int(-1, 1), "0"),
    par("link", nc_("layout param", "Links"), SW, "1"),
];
const P_TRACKER: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a Custom layout habit tracker: its rows (one a habit), its columns, how many
    // numbered columns, the width of the habits' names, the mark in each cell (one line of about 420 px at 34 px each).
    par("rows", nc_("layout param", "Rows"), int(1, 40), "8"),
    par("cols", nc_("layout param", "Columns"), LytParamType::Choice(CH_TRACK), "days"),
    par("count", nc_("layout param", "Count"), int(1, 31), "10"),
    par("names", nc_("layout param", "Names width"), mm(1500, 6000, 100), "3000"),
    par("mark", nc_("layout param", "Mark"), LytParamType::Choice(CH_MARK), "square"),
];
const P_TABS: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a planner's tabs in a Custom layout: which tabs, and a tab to the planner's index
    // and one to its year page (one line of about 420 px at 34 px each).
    par("items", nc_("layout param", "Tabs"), LytParamType::Choice(CH_TABS), "months"),
    par("index", nc_("layout param", "Index tab"), SW, "1"),
    par("year", nc_("layout param", "Year tab"), SW, "1"),
    // (empty: the head's baked names.index and names.year, as before; older builds ignore these keys)
    // TRANSLATORS: the word the Index tab and the Year tab of a Custom layout's Tabs block print, which the owner may
    // change (empty: the planner's own word, "Index" and the year or "Year"; one line of about 420 px at 34 px each).
    par("index.text", nc_("layout param", "Index tab word"), LytParamType::Text, ""),
    par("year.text", nc_("layout param", "Year tab word"), LytParamType::Text, ""),
];
const P_INDEX: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a planner's index in a Custom layout: how many rows (0 fits as many as there is room
    // for) and the page numbers beside them (one line of about 420 px at 34 px each).
    par("rows", nc_("layout param", "Rows"), int(0, 60), "0"),
    par("pages", nc_("layout param", "Page numbers"), SW, "1"),
];
const P_NODE: &[LytParamDef] = &[
    // TRANSLATORS: the settings every Custom layout region has: its frame, a caption over it, the space inside its
    // frame (one line of about 420 px at 34 px each).
    par("frame", nc_("layout param", "Frame"), LytParamType::Choice(CH_FRAME), "none"),
    par("caption", nc_("layout param", "Caption"), LytParamType::Text, ""),
    par("pad", nc_("layout param", "Padding"), mm(0, 1000, 50), "0"),
];
/// A region's keys no sheet row shows (#527): `role=center` marks a centered page's center (lyt_frame_of; the only
/// role so far). Kept by lyt_set_block, moved by lyt_split_inside.
const P_STRUCT: &[LytParamDef] = &[par("role", "", LytParamType::Choice(CH_ROLE), "")];
const CH_ROLE: &[(&str, &str)] = &[("center", "")];
const P_SPLIT: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a Custom layout region split in parts: lines between the parts and the space between
    // them (one line of about 420 px at 34 px each).
    par("lines", nc_("layout param", "Lines between"), SW, "0"),
    par("gap", nc_("layout param", "Gap"), mm(0, 1000, 50), "0"),
];
const P_REPEAT: &[LytParamDef] = &[
    // TRANSLATORS: the settings of a Custom layout region repeated in cells: how many cells, what each stands for (a
    // day, a week, a month), the span dated cells cover, columns, cells linking to their pages in a planner, lines and
    // space between the cells (one line of about 420 px at 34 px each).
    par("count", nc_("layout param", "Count"), int(1, LYT_REPEAT_MAX as i32), "7"),
    par("each", nc_("layout param", "Each"), LytParamType::Choice(CH_EACH), "none"),
    par("from", nc_("layout param", "From"), LytParamType::Choice(CH_FROM), "none"),
    par("cols", nc_("layout param", "Columns"), int(1, 12), "1"),
    par("link", nc_("layout param", "Links"), SW, "0"),
    par("lines", nc_("layout param", "Lines between"), SW, "0"),
    par("gap", nc_("layout param", "Gap"), mm(0, 1000, 50), "0"),
];

const fn block(word: &'static str, label: &'static str, icon: IconKind, params: &'static [LytParamDef], min_w: u32, min_h: u32, planner: bool) -> LytBlockDef {
    LytBlockDef { word, label, icon, params, min_w, min_h, planner }
}

/// The blocks, append-only (2.3 of the design). Each label is a msgid in context "layout block". (The word `blank` keeps
/// its meaning, labelled Background since #527: white where the page has no background.)
static BLOCKS: [LytBlockDef; 9] = [
    // TRANSLATORS: the kinds of block a Custom layout region holds, on the Custom layout sheet's block chooser (a
    // chip's name under its icon, about 230 px at 34 px, two lines at most): a region that shows the page's
    // background (a pattern chosen for the whole page, or plain white), an embedded paper (any of the papers), a
    // heading (a date or a title), a checklist, a schedule of hours, a month's calendar, a habit tracker (a grid of
    // rows and day columns), a planner's tabs and a planner's index of pages.
    block("blank", nc_("layout block", "Background"), IconKind::None, &[], 500, 500, false),
    block("paper", nc_("layout block", "Paper"), IconKind::Paper, P_PAPER, 1000, 1000, false),
    block("heading", nc_("layout block", "Heading"), IconKind::Rename, P_HEADING, 2000, 800, false),
    block("checklist", nc_("layout block", "Checklist"), IconKind::Check, P_CHECKLIST, 2500, 1000, false),
    block("schedule", nc_("layout block", "Schedule"), IconKind::Clock, P_SCHEDULE, 2500, 4000, false),
    block("month", nc_("layout block", "Month"), IconKind::Calendar, P_MONTH, 3500, 3000, false),
    // (a tracker's chip shows circles to fill, unlike the month's grid of days)
    block("tracker", nc_("layout block", "Tracker"), IconKind::Bubbles, P_TRACKER, 4000, 2000, false),
    // (8 x 40 mm as a column of tabs, 40 x 8 as a row: oriented by the region's shape)
    block("tabs", nc_("layout block", "Tabs"), IconKind::Link, P_TABS, 800, 4000, true),
    block("index", nc_("layout block", "Index"), IconKind::Agenda, P_INDEX, 4000, 3000, true),
];

pub fn lyt_blocks() -> &'static [LytBlockDef] {
    &BLOCKS
}
pub fn lyt_block(word: &str) -> Option<&'static LytBlockDef> {
    BLOCKS.iter().find(|b| b.word == word)
}
pub fn lyt_node_params() -> &'static [LytParamDef] {
    P_NODE
}
pub fn lyt_split_params() -> &'static [LytParamDef] {
    P_SPLIT
}
pub fn lyt_repeat_params() -> &'static [LytParamDef] {
    P_REPEAT
}

/// The definition of `key` on a node of `word`: the block's own parameters first, then those every node takes,
/// then a split's or a repeat's. None for a key no definition has (an unknown key: carried, never drawn).
pub fn lyt_param_def(word: &str, key: &str) -> Option<&'static LytParamDef> {
    let own: &'static [LytParamDef] = match lyt_block(word) {
        Some(b) => b.params,
        None => &[],
    };
    let extra: &'static [LytParamDef] = match word {
        "down" | "across" => P_SPLIT,
        "repeat" => P_REPEAT,
        _ => &[],
    };
    own.iter().chain(P_NODE).chain(P_STRUCT).chain(extra).find(|d| d.key == key)
}

/// Whether v is a value of type ty (a number in its range, one of its choices, a paper the pickers offer...).
pub fn lyt_param_valid(ty: &LytParamType, v: &str) -> bool {
    match *ty {
        LytParamType::Int { min, max, .. } => dec_i64(v).is_some_and(|x| x >= min as i64 && x <= max as i64),
        LytParamType::Mm { min, max, .. } => dec_u32(v).is_some_and(|x| x >= min && x <= max),
        LytParamType::Choice(list) => list.iter().any(|(val, _)| *val == v),
        LytParamType::Text => true,
        LytParamType::Paper => dec_u32(v).is_some_and(|k| {
            let k = PaperKind(k);
            k.0 < PAPER_COUNT as u32 || (paper_is_custom(k) && paper_is_known(k))
        }),
        LytParamType::Switch => v == "0" || v == "1",
    }
}

/// a parameter's value or its registry default ("" when neither). A value its definition does not take (a number
/// out of range, a choice this build lacks) reads as the default, as the node is then drawn; a key with no
/// definition reads as written.
pub fn lyt_param<'a>(doc: &'a LytDoc, node: u16, key: &str) -> &'a str {
    let Some(n) = doc.node(node) else { return "" };
    let def = lyt_param_def(&n.word, key);
    match (n.param(key), def) {
        (Some(v), Some(d)) if lyt_param_valid(&d.ty, v) => v,
        (Some(v), None) => v,
        (_, Some(d)) => d.default,
        (None, None) => "",
    }
}

/// The block a node draws as: its word's, else the first known one of its `else` (a comma list, at most two
/// hops), else None (it draws white). A container is no block (None).
pub fn lyt_block_of(n: &LytNode) -> Option<&'static LytBlockDef> {
    if let Some(b) = lyt_block(&n.word) {
        return Some(b);
    }
    if n.is_container() {
        return None;
    }
    n.param("else")?.split(',').take(2).find_map(lyt_block)
}

// ---- names, words and numbers ----

const MONTHS: [&str; 12] = [
    // TRANSLATORS: the months' full names, as a Custom layout or a planner prints them on a page ("January 2027" over a
    // month's calendar, in a dated heading, on a planner's tabs). They are baked into the layout when it is made, so a
    // page keeps them whatever the language later. In the language's own capitals (lowercase in Spanish).
    nc_("month name", "January"),
    nc_("month name", "February"),
    nc_("month name", "March"),
    nc_("month name", "April"),
    nc_("month name", "May"),
    nc_("month name", "June"),
    nc_("month name", "July"),
    nc_("month name", "August"),
    nc_("month name", "September"),
    nc_("month name", "October"),
    nc_("month name", "November"),
    nc_("month name", "December"),
];
// (util.rs's short months, the same msgids)
const MONTHS_SHORT: [&str; 12] = [
    nc_("month", "Jan"),
    nc_("month", "Feb"),
    nc_("month", "Mar"),
    nc_("month", "Apr"),
    nc_("month", "May"),
    nc_("month", "Jun"),
    nc_("month", "Jul"),
    nc_("month", "Aug"),
    nc_("month", "Sep"),
    nc_("month", "Oct"),
    nc_("month", "Nov"),
    nc_("month", "Dec"),
];
/// Month m (1 to 12) by its name in the language in use, full or short.
pub fn month_label(m: u32, short: bool) -> &'static str {
    let i = (m.clamp(1, 12) - 1) as usize;
    if short {
        c_("month", MONTHS_SHORT[i])
    } else {
        c_("month name", MONTHS[i])
    }
}
const WEEKDAYS: [&str; 7] = [
    // TRANSLATORS: the weekdays' full names, Monday first, as a Custom layout prints them on a dated page ("Monday 4
    // January 2027"); baked into the layout when it is made. In the language's own capitals (lowercase in Spanish).
    nc_("weekday", "Monday"),
    nc_("weekday", "Tuesday"),
    nc_("weekday", "Wednesday"),
    nc_("weekday", "Thursday"),
    nc_("weekday", "Friday"),
    nc_("weekday", "Saturday"),
    nc_("weekday", "Sunday"),
];
const WEEKDAYS_SHORT: [&str; 7] = [
    // TRANSLATORS: the weekdays' short names, Monday first, over a Custom layout's week columns and day headings ("Mon
    // 4"): at most 3 or 4 letters, in about 60 px at 28 px.
    nc_("weekday short", "Mon"),
    nc_("weekday short", "Tue"),
    nc_("weekday short", "Wed"),
    nc_("weekday short", "Thu"),
    nc_("weekday short", "Fri"),
    nc_("weekday short", "Sat"),
    nc_("weekday short", "Sun"),
];
const WEEKDAYS_NARROW: [&str; 7] = [
    // TRANSLATORS: the weekdays' narrowest names, over a month calendar's columns in a Custom layout (one letter where
    // the language has one, as M T W T F S S in English). The English given is the weekday's full name, so that each
    // day can have its own letter (Spanish's Tuesday and Thursday are M and J): write only the narrow form.
    // Untranslated, the English full name's first letter is printed.
    nc_("weekday narrow", "Monday"),
    nc_("weekday narrow", "Tuesday"),
    nc_("weekday narrow", "Wednesday"),
    nc_("weekday narrow", "Thursday"),
    nc_("weekday narrow", "Friday"),
    nc_("weekday narrow", "Saturday"),
    nc_("weekday narrow", "Sunday"),
];
/// The head keys of the date formats, and their English
const FMT_KEYS: [&str; 4] = ["fmt.day", "fmt.week", "fmt.month", "fmt.weekname"];
const FMTS: [&str; 4] = [
    // TRANSLATORS: how a Custom layout or a planner writes a date, with the parts in braces filled in (keep each {name}
    // as it is, in any order; {d} is the day's number, {weekday} and {month} the full names above): a day ("Monday 4
    // January 2027"), a week ("Week 1"), a month ("January 2027") and a week with its year ("Week 1, 2027", a planner's
    // page name). Baked into the layout when it is made.
    nc_("date format", "{weekday} {d} {month} {year}"),
    nc_("date format", "Week {week}"),
    nc_("date format", "{month} {year}"),
    nc_("date format", "Week {week}, {year}"),
];
const PLANNER_WORDS: [(&str, &str); 3] = [
    // TRANSLATORS: the words a planner's tabs and index print: the tab to the planner's index of pages, its pages of
    // notes, and its year page's tab (about 80 px at 28 px on a tab: short).
    ("names.index", nc_("planner", "Index")),
    ("names.notes", nc_("planner", "Notes")),
    ("names.year", nc_("planner", "Year")),
];

fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= LYT_KEY_MAX && k.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'.' || c == b'_' || c == b'-')
}
fn word_ok(w: &str) -> bool {
    key_ok(w) && !w.contains('.')
}
fn value_ok(v: &str) -> bool {
    v.len() <= LYT_VALUE_MAX && !v.bytes().any(|c| c == 0 || c == b'\n' || c == b'\r')
}
fn id_digits(id: u16) -> usize {
    if id >= 100 {
        3
    } else if id >= 10 {
        2
    } else {
        1
    }
}
// "n.<id>." and key within LYT_KEY_MAX
fn param_key_ok(id: u16, key: &str) -> bool {
    key_ok(key) && key != "kids" && key != "sizes" && 3 + id_digits(id) + key.len() <= LYT_KEY_MAX
}
// v without line ends and NULs, cut to `cap` bytes between two characters
fn clean_value(v: &str, cap: usize) -> String {
    let s: String = v.chars().filter(|&c| c != '\n' && c != '\r' && c != '\0').collect();
    cut_at_bytes(&s, cap.min(LYT_VALUE_MAX)).to_string()
}
// A decimal number with no sign, no leading zero (but "0") and at most 9 digits.
// (ten digits: a custom music paper is 0x4... in decimal; parse refuses what passes u32)
fn dec_u32(s: &str) -> Option<u32> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 10 || (b.len() > 1 && b[0] == b'0') || !b.iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}
// The same with an optional '-' (never "-0").
fn dec_i64(s: &str) -> Option<i64> {
    match s.strip_prefix('-') {
        Some(r) => dec_u32(r).filter(|&v| v != 0).map(|v| -(v as i64)),
        None => dec_u32(s).map(|v| v as i64),
    }
}
fn parse_id(s: &str) -> Option<u16> {
    dec_u32(s).filter(|&v| v >= 1 && v <= LYT_ID_MAX as u32).map(|v| v as u16)
}
fn parse_kids(v: &str) -> Option<Vec<u16>> {
    let mut out = Vec::new();
    if v.is_empty() {
        return Some(out);
    }
    out.try_reserve(v.len() / 2 + 1).ok()?;
    for t in v.split(',') {
        out.push(parse_id(t)?);
    }
    Some(out)
}
fn parse_size(t: &str) -> Option<LytSize> {
    if t == "=" {
        return Some(LytSize::Auto);
    }
    if let Some(w) = t.strip_prefix('*') {
        return dec_u32(w).filter(|&w| (1..=LYT_SHARE_MAX).contains(&w)).map(LytSize::Share);
    }
    dec_u32(t).filter(|&v| v <= LYT_SIZE_MM_MAX).map(LytSize::Mm)
}
fn size_ok(s: LytSize) -> bool {
    match s {
        LytSize::Mm(v) => v <= LYT_SIZE_MM_MAX,
        LytSize::Share(w) => (1..=LYT_SHARE_MAX).contains(&w),
        LytSize::Auto => true,
    }
}
fn parse_sizes(v: &str) -> Option<Vec<LytSize>> {
    let mut out = Vec::new();
    if v.is_empty() {
        return Some(out);
    }
    out.try_reserve(v.len() / 2 + 1).ok()?;
    for t in v.split(',') {
        out.push(parse_size(t)?);
    }
    Some(out)
}
fn size_text(s: LytSize) -> String {
    match s {
        LytSize::Mm(v) => v.to_string(),
        LytSize::Share(w) => format!("*{w}"),
        LytSize::Auto => "=".to_string(),
    }
}
fn join_ids(v: &[u16]) -> String {
    v.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",")
}
fn known_container(w: &str) -> bool {
    matches!(w, "down" | "across" | "repeat")
}

// Sorted insert or replace in a list of (key, value) kept sorted bytewise.
fn put(list: &mut Vec<(String, String)>, key: &str, v: String) {
    if let Some(p) = list.iter_mut().find(|p| p.0 == key) {
        p.1 = v;
        return;
    }
    let at = list.iter().position(|(k, _)| k.as_bytes() > key.as_bytes()).unwrap_or(list.len());
    list.insert(at, (key.to_string(), v));
}

impl LytDoc {
    pub fn name(&self) -> &str {
        self.head("name").unwrap_or("")
    }
    pub fn head(&self, key: &str) -> Option<&str> {
        self.head.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    /// Sets a head key (kept sorted). A key outside [a-z0-9._-] (1 to 63 bytes), `root` or one under `n.` is
    /// ignored; the value loses line ends and NULs and is cut to fit its line.
    pub fn set_head(&mut self, key: &str, v: &str) {
        if !key_ok(key) || key == "root" || key.starts_with("n.") {
            return;
        }
        let v = clean_value(v, LYT_LINE_MAX - key.len() - 1);
        put(&mut self.head, key, v);
    }
    /// Takes a head key away (nothing when it is not there).
    pub fn remove_head(&mut self, key: &str) {
        self.head.retain(|(k, _)| k != key);
    }
    pub fn node(&self, id: u16) -> Option<&LytNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn node_mut(&mut self, id: u16) -> Option<&mut LytNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }
}
impl LytNode {
    pub fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    /// the value as an integer, `def` when absent or not a decimal integer
    pub fn param_i(&self, key: &str, def: i64) -> i64 {
        self.param(key).and_then(dec_i64).unwrap_or(def)
    }
    /// Sets a parameter (kept sorted). `kids`, `sizes` and a key outside [a-z0-9._-] (or too long for
    /// "n.<id>.<key>" in 63 bytes) are ignored; the value loses line ends and NULs and is cut to fit its line.
    pub fn set_param(&mut self, key: &str, v: &str) {
        if !param_key_ok(self.id, key) {
            return;
        }
        let v = clean_value(v, LYT_LINE_MAX - (3 + id_digits(self.id) + key.len() + 1));
        put(&mut self.params, key, v);
    }
    pub fn remove_param(&mut self, key: &str) {
        self.params.retain(|(k, _)| k != key);
    }
    pub fn axis(&self) -> Option<LytAxis> {
        match self.word.as_str() {
            "down" => Some(LytAxis::Down),
            "across" => Some(LytAxis::Across),
            _ => None,
        }
    }
    pub fn is_repeat(&self) -> bool {
        self.word == "repeat"
    }
    pub fn is_container(&self) -> bool {
        known_container(&self.word)
    }
}
impl LytVars {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.pairs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    /// Sets a binding (kept sorted); a key outside [a-z0-9._-] is ignored, the value loses line ends and NULs.
    pub fn set(&mut self, k: &str, v: &str) {
        if !key_ok(k) {
            return;
        }
        let v = clean_value(v, LYT_LINE_MAX - k.len() - 1);
        put(&mut self.pairs, k, v);
    }
    pub fn date(&self) -> Option<CivilDate> {
        self.get("date").and_then(civil_parse)
    }
}

// ---- text ----

/// Parses a description (2.2 and 2.7 of the design): refused whole for a wrong header, a cap exceeded, a NUL,
/// invalid UTF-8, an overlong line, a line that is not `key=value`, a malformed key or node id, a duplicate key or
/// a broken tree. Comments (`#`) and blank lines are skipped, one CR before each LF dropped. A major above
/// LYT_MAJOR is Major(n).
pub fn lyt_parse(text: &[u8]) -> Result<LytDoc, LytErr> {
    use std::collections::BTreeMap;
    #[derive(Default)]
    struct NodeIn {
        word: Option<String>,
        kids: Option<Vec<u16>>,
        sizes: Option<Vec<LytSize>>,
        params: Vec<(String, String)>,
    }
    if text.len() > LYT_FILE_MAX {
        return Err(LytErr::TooBig);
    }
    let mut major = 0u32;
    let mut root: Option<u16> = None;
    let mut head: BTreeMap<String, String> = BTreeMap::new();
    let mut nodes: BTreeMap<u16, NodeIn> = BTreeMap::new();
    let mut rest = text;
    let mut no: u32 = 0;
    while !rest.is_empty() {
        let (line, next) = match rest.iter().position(|&c| c == b'\n') {
            Some(i) => (&rest[..i], &rest[i + 1..]),
            None => (rest, &rest[rest.len()..]),
        };
        rest = next;
        no += 1;
        if no as usize > LYT_LINES_MAX {
            return Err(LytErr::Caps);
        }
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.len() > LYT_LINE_MAX {
            return Err(LytErr::Line(no));
        }
        if line.iter().any(|&c| c == 0 || c == b'\r') {
            return Err(LytErr::Text(no));
        }
        let Ok(s) = std::str::from_utf8(line) else { return Err(LytErr::Text(no)) };
        if no == 1 {
            let m = s.strip_prefix(LYT_HEADER).and_then(|r| r.strip_prefix(' ')).and_then(dec_u32).ok_or(LytErr::Header)?;
            if m == 0 {
                return Err(LytErr::Header);
            }
            if m > LYT_MAJOR {
                return Err(LytErr::Major(m));
            }
            major = m;
            continue;
        }
        if s.starts_with('#') || s.bytes().all(|c| c == b' ' || c == b'\t') {
            continue;
        }
        let Some((k, v)) = s.split_once('=') else { return Err(LytErr::Line(no)) };
        if !key_ok(k) {
            return Err(LytErr::Line(no));
        }
        if k == "root" {
            if root.is_some() {
                return Err(LytErr::Duplicate(no));
            }
            root = Some(parse_id(v).ok_or(LytErr::Line(no))?);
            continue;
        }
        let Some(r) = k.strip_prefix("n.") else {
            if head.contains_key(k) {
                return Err(LytErr::Duplicate(no));
            }
            head.insert(k.to_string(), v.to_string());
            continue;
        };
        let (ids, sub) = match r.split_once('.') {
            Some((a, b)) => (a, Some(b)),
            None => (r, None),
        };
        let id = parse_id(ids).ok_or(LytErr::Line(no))?;
        if !nodes.contains_key(&id) && nodes.len() >= LYT_NODES_MAX {
            return Err(LytErr::Caps);
        }
        let n = nodes.entry(id).or_default();
        let keys = n.kids.is_some() as usize + n.sizes.is_some() as usize + n.params.len();
        match sub {
            None => {
                if !word_ok(v) {
                    return Err(LytErr::Line(no));
                }
                if n.word.is_some() {
                    return Err(LytErr::Duplicate(no));
                }
                n.word = Some(v.to_string());
            }
            Some("") => return Err(LytErr::Line(no)),
            Some(sk) => {
                let dup = match sk {
                    "kids" => n.kids.is_some(),
                    "sizes" => n.sizes.is_some(),
                    _ => n.params.iter().any(|(a, _)| a == sk),
                };
                if dup {
                    return Err(LytErr::Duplicate(no));
                }
                if keys >= LYT_KEYS_MAX {
                    return Err(LytErr::Caps);
                }
                match sk {
                    "kids" => n.kids = Some(parse_kids(v).ok_or(LytErr::Node(id))?),
                    "sizes" => n.sizes = Some(parse_sizes(v).ok_or(LytErr::Node(id))?),
                    _ => {
                        n.params.try_reserve(1).map_err(|_| LytErr::Caps)?;
                        n.params.push((sk.to_string(), v.to_string()));
                    }
                }
            }
        }
    }
    if no == 0 {
        return Err(LytErr::Header);
    }
    let root = root.ok_or(LytErr::Tree)?;
    let mut out = Vec::new();
    out.try_reserve(nodes.len()).map_err(|_| LytErr::Caps)?;
    for (id, n) in nodes {
        let Some(word) = n.word else { return Err(LytErr::Node(id)) };
        let mut params = n.params;
        lyt_sort_by(&mut params, |a, b| a.0 < b.0);
        out.push(LytNode { id, word, kids: n.kids.unwrap_or_default(), sizes: n.sizes.unwrap_or_default(), params });
    }
    let mut hv = Vec::new();
    hv.try_reserve(head.len()).map_err(|_| LytErr::Caps)?;
    hv.extend(head);
    let doc = LytDoc { major, head: hv, root, nodes: out };
    check_tree(&doc)?;
    Ok(doc)
}

// The tree's rules and every field's form (what lyt_parse makes always passes): 2.2 and 2.7 of the design.
fn check_tree(doc: &LytDoc) -> Result<(), LytErr> {
    if doc.major == 0 {
        return Err(LytErr::Header);
    }
    if doc.major > LYT_MAJOR {
        return Err(LytErr::Major(doc.major));
    }
    if doc.nodes.len() > LYT_NODES_MAX {
        return Err(LytErr::Caps);
    }
    let mut prev: Option<&str> = None;
    for (k, v) in &doc.head {
        if !key_ok(k) || k == "root" || k.starts_with("n.") {
            return Err(LytErr::Line(0));
        }
        if prev.is_some_and(|p| p.as_bytes() >= k.as_bytes()) {
            return Err(LytErr::Duplicate(0));
        }
        if !value_ok(v) || k.len() + 1 + v.len() > LYT_LINE_MAX {
            return Err(LytErr::Text(0));
        }
        prev = Some(k);
    }
    let max = LYT_ID_MAX as usize;
    let mut at = vec![0u16; max + 1];
    let mut last = 0u16;
    for (i, n) in doc.nodes.iter().enumerate() {
        if n.id == 0 || n.id > LYT_ID_MAX || n.id <= last {
            return Err(LytErr::Node(n.id));
        }
        last = n.id;
        at[n.id as usize] = i as u16 + 1;
    }
    if doc.root == 0 || doc.root > LYT_ID_MAX || at[doc.root as usize] == 0 {
        return Err(LytErr::Tree);
    }
    let mut parent = vec![0u16; max + 1];
    for n in &doc.nodes {
        if !word_ok(&n.word) {
            return Err(LytErr::Node(n.id));
        }
        let mut pk: Option<&str> = None;
        for (k, v) in &n.params {
            if !param_key_ok(n.id, k) || pk.is_some_and(|p| p.as_bytes() >= k.as_bytes()) || !value_ok(v) {
                return Err(LytErr::Node(n.id));
            }
            pk = Some(k);
        }
        if !n.kids.is_empty() as usize + !n.sizes.is_empty() as usize + n.params.len() > LYT_KEYS_MAX {
            return Err(LytErr::Caps);
        }
        if (!n.sizes.is_empty() && n.sizes.len() != n.kids.len()) || !n.sizes.iter().all(|&s| size_ok(s)) {
            return Err(LytErr::Node(n.id));
        }
        let bad = match n.word.as_str() {
            "down" | "across" => n.kids.is_empty(),
            "repeat" => n.kids.len() != 1,
            w => lyt_block(w).is_some() && !n.kids.is_empty(),
        };
        if bad {
            return Err(LytErr::Node(n.id));
        }
        for &k in &n.kids {
            if k == 0 || k > LYT_ID_MAX || at[k as usize] == 0 {
                return Err(LytErr::Node(n.id));
            }
            if k == doc.root || k == n.id || parent[k as usize] != 0 {
                return Err(LytErr::Tree);
            }
            parent[k as usize] = n.id;
        }
    }
    // Cycles: a walk up the parents longer than there are nodes goes round one. Then the levels.
    let mut levels = vec![0usize; doc.nodes.len()];
    for (i, n) in doc.nodes.iter().enumerate() {
        let (mut up, mut steps) = (n.id, 0usize);
        while parent[up as usize] != 0 {
            up = parent[up as usize];
            steps += 1;
            if steps > doc.nodes.len() {
                return Err(LytErr::Tree);
            }
        }
        levels[i] = steps + 1;
    }
    if levels.iter().any(|&l| l > LYT_DEPTH_MAX) {
        return Err(LytErr::Caps);
    }
    Ok(())
}

/// Ok when doc is a description lyt_parse would read back as it is: the tree's rules, every key and value in form,
/// and its canonical text within the caps (bytes, lines, line length).
pub fn lyt_check(doc: &LytDoc) -> Result<(), LytErr> {
    check_tree(doc)?;
    let text = lyt_write(doc);
    if text.len() > LYT_FILE_MAX {
        return Err(LytErr::TooBig);
    }
    let mut lines = 0usize;
    for (i, l) in text.split_terminator('\n').enumerate() {
        lines += 1;
        if l.len() > LYT_LINE_MAX {
            return Err(LytErr::Line(i as u32 + 1));
        }
    }
    if lines > LYT_LINES_MAX {
        return Err(LytErr::Caps);
    }
    Ok(())
}

/// The canonical text: line 1, the head keys (root among them) sorted bytewise, then each node in ascending id, its
/// word line and then its keys sorted bytewise; LF line ends; comments dropped.
pub fn lyt_write(doc: &LytDoc) -> String {
    let mut out = String::new();
    out.push_str(LYT_HEADER);
    out.push(' ');
    out.push_str(&doc.major.to_string());
    out.push('\n');
    let root = doc.root.to_string();
    let mut head: Vec<(&str, &str)> = doc.head.iter().filter(|(k, _)| k != "root").map(|(k, v)| (k.as_str(), v.as_str())).collect();
    head.push(("root", &root));
    lyt_sort_by(&mut head, |a, b| a.0 < b.0);
    for (k, v) in head {
        out.push_str(k);
        out.push('=');
        out.push_str(v);
        out.push('\n');
    }
    let mut nodes: Vec<&LytNode> = doc.nodes.iter().collect();
    lyt_sort_by(&mut nodes, |a, b| a.id < b.id);
    for n in nodes {
        out.push_str(&format!("n.{}={}\n", n.id, n.word));
        let kids = join_ids(&n.kids);
        let sizes = n.sizes.iter().map(|&s| size_text(s)).collect::<Vec<_>>().join(",");
        let mut keys: Vec<(&str, &str)> = n.params.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        if !n.kids.is_empty() {
            keys.push(("kids", &kids));
        }
        if !n.sizes.is_empty() {
            keys.push(("sizes", &sizes));
        }
        lyt_sort_by(&mut keys, |a, b| a.0 < b.0);
        for (k, v) in keys {
            out.push_str(&format!("n.{}.{}={}\n", n.id, k, v));
        }
    }
    out
}

const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const FNV_BASIS: u64 = 0xcbf2_9ce4_8422_2325 ^ 0x6c61_796f_7574_0001;
fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h = (h ^ b as u64).wrapping_mul(FNV_PRIME);
    }
    h
}

/// FNV-1a 64 of the canonical text, with the offset basis xor 0x6c61796f75740001: equal layouts, equal keys.
pub fn lyt_key(doc: &LytDoc) -> u64 {
    fnv(FNV_BASIS, lyt_write(doc).as_bytes())
}

fn recipe_size(s: LytSize) -> String {
    match s {
        LytSize::Mm(v) => {
            let t = (v as u64 + 5) / 10; // tenths of a mm, rounded
            if t.is_multiple_of(10) {
                format!(" {}mm", t / 10)
            } else {
                format!(" {}.{}mm", t / 10, t % 10)
            }
        }
        LytSize::Share(w) => format!(" *{w}"),
        LytSize::Auto => String::new(),
    }
}

/// The one-line recipe, for probes and scenarios (2.2): `down[heading 10mm | repeat(7 day)[heading] *3 | paper:10
/// *2]`. A block is its word (a paper's with `:kind`), a container its word (a repeat's with `(count each)`) and its
/// kids in brackets, each followed by its size (`14mm`, one decimal at most, or `*3`; nothing for auto). "" for a
/// description lyt_check refuses.
pub fn lyt_recipe(doc: &LytDoc) -> String {
    enum Item {
        Node(u16),
        Text(String),
    }
    if check_tree(doc).is_err() {
        return String::new();
    }
    let mut out = String::new();
    let mut st = vec![Item::Node(doc.root)];
    while let Some(it) = st.pop() {
        let id = match it {
            Item::Text(t) => {
                out.push_str(&t);
                continue;
            }
            Item::Node(id) => id,
        };
        let Some(n) = doc.node(id) else { continue };
        out.push_str(&n.word);
        if n.word == "paper" {
            out.push(':');
            out.push_str(lyt_param(doc, id, "kind"));
        }
        if n.is_repeat() {
            out.push_str(&format!("({} {})", lyt_param(doc, id, "count"), lyt_param(doc, id, "each")));
        }
        if !n.is_container() {
            continue;
        }
        // (pushed last first: the stack gives them back in order)
        st.push(Item::Text("]".to_string()));
        for (i, &k) in n.kids.iter().enumerate().rev() {
            st.push(Item::Text(recipe_size(n.sizes.get(i).copied().unwrap_or(LytSize::Auto))));
            st.push(Item::Node(k));
            if i > 0 {
                st.push(Item::Text(" | ".to_string()));
            }
        }
        st.push(Item::Text("[".to_string()));
    }
    out
}

/// The features a description's `need=` may name that this build draws (none yet: every feature so far is a block or
/// a key, which older builds draw as plain paper or ignore).
const LYT_FEATURES: &[&str] = &[];

/// need= names a feature this build lacks, or the major is newer
pub fn lyt_newer(doc: &LytDoc) -> bool {
    doc.major > LYT_MAJOR || doc.head("need").is_some_and(|n| n.split(',').any(|f| !f.is_empty() && !LYT_FEATURES.contains(&f)))
}

/// A page's bindings: `key=value` lines, at most LYT_VARS_MAX bytes, keys as a description's, no key twice. None
/// when they break a rule (the page then has none).
pub fn lyt_vars_parse(text: &[u8]) -> Option<LytVars> {
    if text.len() > LYT_VARS_MAX {
        return None;
    }
    let mut v = LytVars::default();
    for line in text.split(|&c| c == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.len() > LYT_LINE_MAX || line.iter().any(|&c| c == 0 || c == b'\r') {
            return None;
        }
        let s = std::str::from_utf8(line).ok()?;
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let (k, val) = s.split_once('=')?;
        if !key_ok(k) || v.get(k).is_some() {
            return None;
        }
        v.pairs.try_reserve(1).ok()?;
        put(&mut v.pairs, k, val.to_string());
    }
    Some(v)
}

/// A stable insertion sort, `less` the strict order. The layout's lists are short and mostly sorted already (a head's
/// keys, a node's params, a split's kids, the bindings), and this loop costs the Kindle binary a few hundred bytes a
/// use where the standard library's stable sort costs several KB for every closure it is given.
pub fn lyt_sort_by<T>(v: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && less(&v[j], &v[j - 1]) {
            v.swap(j, j - 1);
            j -= 1;
        }
    }
}

pub fn lyt_vars_write(v: &LytVars) -> String {
    let mut p: Vec<&(String, String)> = v.pairs.iter().collect();
    lyt_sort_by(&mut p, |a, b| a.0 < b.0);
    let mut out = String::new();
    for (k, val) in p {
        out.push_str(k);
        out.push('=');
        out.push_str(val);
        out.push('\n');
    }
    out
}

// A head list of names (comma-separated) with exactly n of them, else None (the English then).
fn names<'a>(doc: &'a LytDoc, key: &str, n: usize) -> Option<Vec<&'a str>> {
    let v: Vec<&str> = doc.head(key)?.split(',').collect();
    (v.len() == n).then_some(v)
}
fn name_at(doc: &LytDoc, key: &str, english: &[&'static str], i: usize, out: &mut String) {
    match names(doc, key, english.len()) {
        Some(v) => out.push_str(v[i]),
        None if key == "names.w1" => out.extend(english[i].chars().next()),
        None => out.push_str(english[i]),
    }
}
fn week_start_of(doc: &LytDoc) -> u8 {
    if doc.head("weekstart") == Some("6") {
        CAL_SUNDAY
    } else {
        CAL_MONDAY
    }
}

// One token's text into out ({date}, {weekday}, ...: 2.5 of the design). {date} and {fmt.*} are date formats: with
// no date bound they are nothing (so an undated heading's text is empty and draws its write-in line). At depth 1
// (inside a format) they are nothing too: a format expands one level.
fn token(doc: &LytDoc, vars: &LytVars, tok: &str, depth: u8, out: &mut String) {
    let date = vars.date();
    let wday = date.map(civil_weekday).or_else(|| vars.get("wday").and_then(dec_u32).filter(|&w| w < 7).map(|w| w as u8));
    let mnum = date.map(|d| d.m).or_else(|| vars.get("mnum").and_then(dec_u32).filter(|&m| (1..=12).contains(&m)).map(|m| m as u8));
    match tok {
        "date" if depth == 0 && date.is_some() => expand(doc, vars, fmt_text(doc, "fmt.day"), 1, out),
        "weekday" => wday.into_iter().for_each(|w| name_at(doc, "names.weekday", &WEEKDAYS, w as usize, out)),
        "wd" => wday.into_iter().for_each(|w| name_at(doc, "names.wd", &WEEKDAYS_SHORT, w as usize, out)),
        "w1" => wday.into_iter().for_each(|w| name_at(doc, "names.w1", &WEEKDAYS_NARROW, w as usize, out)),
        "month" => mnum.into_iter().for_each(|m| name_at(doc, "names.month", &MONTHS, m as usize - 1, out)),
        "mon" => mnum.into_iter().for_each(|m| name_at(doc, "names.mon", &MONTHS_SHORT, m as usize - 1, out)),
        "m" => mnum.into_iter().for_each(|m| out.push_str(&m.to_string())),
        "d" => date.into_iter().for_each(|d| out.push_str(&d.d.to_string())),
        "dd" => date.into_iter().for_each(|d| out.push_str(&format!("{:02}", d.d))),
        // (inside a week's format, depth 2, the year its week belongs to: "Week 1, 2027" for the week from 2026-12-27
        // with Sunday weeks, "Week 1, 2030" for the Monday week from 2029-12-31)
        "year" if depth == 2 => date.into_iter().for_each(|d| out.push_str(&civil_week_year(d, week_start_of(doc)).to_string())),
        "year" => date.into_iter().for_each(|d| out.push_str(&d.y.to_string())),
        "week" => date.into_iter().for_each(|d| out.push_str(&civil_week_number(d, week_start_of(doc)).to_string())),
        "title" | "i" => out.push_str(vars.get(tok).unwrap_or("")),
        _ => {
            if let Some(f) = tok.strip_prefix("fmt.") {
                if depth == 0 && !f.is_empty() && date.is_some() {
                    expand(doc, vars, fmt_text(doc, tok), fmt_depth(tok), out);
                }
            }
        }
    }
}
// A format's text: the head's, else the English of the four this build knows, else "".
fn fmt_text<'a>(doc: &'a LytDoc, key: &str) -> &'a str {
    if let Some(v) = doc.head(key) {
        return v;
    }
    FMT_KEYS.iter().position(|&k| k == key).map_or("", |i| FMTS[i])
}
// One pass over text: `{{` is a brace, `{name}` a token, an unclosed brace is text.
fn expand(doc: &LytDoc, vars: &LytVars, text: &str, depth: u8, out: &mut String) {
    let b = text.as_bytes();
    let (mut i, mut lit) = (0usize, 0usize);
    while i < b.len() {
        if out.len() > 8 * LYT_TEXT_MAX {
            return; // (cut to LYT_TEXT_MAX by the caller anyway)
        }
        if b[i] != b'{' {
            i += 1;
            continue;
        }
        out.push_str(&text[lit..i]);
        if b.get(i + 1) == Some(&b'{') {
            out.push('{');
            i += 2;
        } else if let Some(j) = text[i + 1..].find('}') {
            token(doc, vars, &text[i + 1..i + 1 + j], depth, out);
            i += j + 2;
        } else {
            out.push_str(&text[i..]);
            i = b.len();
        }
        lit = i;
    }
    out.push_str(&text[lit.min(b.len())..]);
}

/// text with its tokens filled in from vars (2.5): `{date}` (the head's fmt.day), `{weekday}`, `{wd}`, `{w1}`, `{d}`,
/// `{dd}`, `{month}`, `{mon}`, `{m}`, `{year}`, `{week}`, `{title}`, `{i}` and `{fmt.<name>}`. One pass; `{{` is a
/// brace (`}` alone is text); an unknown token is nothing, and so is a date token with no date bound (a weekday cell
/// of an undated repeat still has its weekday and a month cell its month: lyt_box_vars). At most LYT_TEXT_MAX bytes,
/// cut between two characters.
pub fn lyt_expand(doc: &LytDoc, vars: &LytVars, text: &str) -> String {
    let mut out = String::new();
    expand(doc, vars, text, 0, &mut out);
    cut_at_bytes(&out, LYT_TEXT_MAX).to_string()
}

/// the head format `key` ("fmt.day", ...) expanded with vars ("" with no date bound: formats are dates)
pub fn lyt_format(doc: &LytDoc, vars: &LytVars, key: &str) -> String {
    let mut out = String::new();
    if vars.date().is_none() {
        return out;
    }
    expand(doc, vars, fmt_text(doc, key), fmt_depth(key), &mut out);
    cut_at_bytes(&out, LYT_TEXT_MAX).to_string()
}
// The depth a format expands at: 2 for a week's (its {year} is the week's year), else 1.
fn fmt_depth(key: &str) -> u8 {
    if matches!(key, "fmt.week" | "fmt.weekname") {
        2
    } else {
        1
    }
}

// A name as a head list holds it: no comma, no line end, trimmed.
fn list_name(s: &str) -> String {
    s.chars().filter(|&c| c != ',' && c != '\n' && c != '\r' && c != '\0').collect::<String>().trim().to_string()
}

/// writes lang, made, names.* and fmt.* from the language in use (so a page prints the same whatever the language
/// later, and on every device)
pub fn lyt_bake_names(doc: &mut LytDoc) {
    doc.set_head("lang", i18n_current());
    doc.set_head("made", GRIMOIRE_VERSION);
    let join = |v: Vec<String>| v.join(",");
    doc.set_head("names.month", &join(MONTHS.iter().map(|&m| list_name(c_("month name", m))).collect()));
    doc.set_head("names.mon", &join(MONTHS_SHORT.iter().map(|&m| list_name(c_("month", m))).collect()));
    doc.set_head("names.weekday", &join(WEEKDAYS.iter().map(|&w| list_name(c_("weekday", w))).collect()));
    doc.set_head("names.wd", &join(WEEKDAYS_SHORT.iter().map(|&w| list_name(c_("weekday short", w))).collect()));
    let narrow = |w: &'static str| -> String {
        let t = c_("weekday narrow", w);
        // (untranslated: the English full name's first letter)
        if t == w {
            w.chars().take(1).collect()
        } else {
            list_name(t)
        }
    };
    doc.set_head("names.w1", &join(WEEKDAYS_NARROW.iter().map(|&w| narrow(w)).collect()));
    for (k, w) in PLANNER_WORDS {
        doc.set_head(k, &list_name(c_("planner", w)));
    }
    for (k, f) in FMT_KEYS.iter().zip(FMTS) {
        doc.set_head(k, c_("date format", f));
    }
}

// ---- edits ----

/// one region of block `word`, names baked (a container word gets blank kids: two for a split, one for a repeat;
/// a word the registry lacks, Blank)
pub fn lyt_new(word: &str) -> LytDoc {
    let mut doc = LytDoc { major: LYT_MAJOR, head: Vec::new(), root: 1, nodes: Vec::new() };
    let blank = |id| LytNode { id, word: "blank".to_string(), ..Default::default() };
    match word {
        "down" | "across" => {
            doc.nodes.push(LytNode { id: 1, word: word.to_string(), kids: vec![2, 3], ..Default::default() });
            doc.nodes.push(blank(2));
            doc.nodes.push(blank(3));
        }
        "repeat" => {
            doc.nodes.push(LytNode { id: 1, word: word.to_string(), kids: vec![2], ..Default::default() });
            doc.nodes.push(blank(2));
        }
        w => doc.nodes.push(LytNode { id: 1, word: if lyt_block(w).is_some() { w } else { "blank" }.to_string(), ..Default::default() }),
    }
    lyt_bake_names(&mut doc);
    doc
}

/// The layout the Custom layout sheet opens on for a page (or a new notebook) on paper k (#527): one region of k, named
/// by its label, when a region takes k (a fixed paper, Blank too, or a custom music layout); None for any other (a
/// picture, a template, another layout), when the host starts as before.
pub fn lyt_start_paper(k: PaperKind) -> Option<LytDoc> {
    let v = k.0.to_string();
    if paper_is_image(k) || paper_is_layout(k) || !lyt_param_valid(&LytParamType::Paper, &v) {
        return None;
    }
    let mut d = lyt_new("paper");
    let root = d.root;
    d.node_mut(root)?.set_param("kind", &v);
    d.set_head("name", crate::paper::paper_label(k));
    lyt_check(&d).ok()?;
    Some(d)
}

/// The tokens of a date: a text holding one prints nothing on a page with no date (DESIGN 2.5 of #493). Every page
/// made from a custom layout has one since #527 (the day it was added).
pub const LYT_DATE_TOKENS: [&str; 11] = ["date", "weekday", "wd", "w1", "month", "mon", "m", "d", "dd", "year", "week"];

pub fn lyt_parent(doc: &LytDoc, node: u16) -> Option<(u16, usize)> {
    doc.nodes.iter().find_map(|n| n.kids.iter().position(|&k| k == node).map(|i| (n.id, i)))
}

/// leaves in reading order (depth first, kids in order, mirror ignored): the regions the builder selects, a repeat's
/// template once. A node of a word this build lacks is a leaf (its kids are not drawn).
pub fn lyt_leaves(doc: &LytDoc) -> Vec<u16> {
    let mut out = Vec::new();
    let mut seen = vec![false; LYT_ID_MAX as usize + 1];
    let mut st = vec![doc.root];
    while let Some(id) = st.pop() {
        if id == 0 || id > LYT_ID_MAX || std::mem::replace(&mut seen[id as usize], true) {
            continue;
        }
        let Some(n) = doc.node(id) else { continue };
        if n.is_container() {
            st.extend(n.kids.iter().rev());
        } else {
            out.push(id);
        }
    }
    out
}

// The ids of node's subtree, node first (pre-order, every word's kids), each once.
fn subtree(doc: &LytDoc, node: u16) -> Vec<u16> {
    let mut out = Vec::new();
    let mut seen = vec![false; LYT_ID_MAX as usize + 1];
    let mut st = vec![node];
    while let Some(id) = st.pop() {
        if id == 0 || id > LYT_ID_MAX || std::mem::replace(&mut seen[id as usize], true) {
            continue;
        }
        let Some(n) = doc.node(id) else { continue };
        out.push(id);
        st.extend(n.kids.iter().rev());
    }
    out
}
fn remove_subtree(doc: &mut LytDoc, node: u16) {
    let ids = subtree(doc, node);
    doc.nodes.retain(|n| !ids.contains(&n.id));
}
fn sort_nodes(doc: &mut LytDoc) {
    lyt_sort_by(&mut doc.nodes, |a, b| a.id < b.id);
}
// Copies src's subtree at `from` into doc under ids free there (the copy's root under `root_id` when given, which
// must be free), lowest first; its root's id, or None when the ids run out.
fn copy_subtree(doc: &mut LytDoc, src: &LytDoc, from: u16, root_id: Option<u16>) -> Option<u16> {
    let max = LYT_ID_MAX as usize;
    let mut used = vec![false; max + 1];
    for n in &doc.nodes {
        used[n.id as usize] = true;
    }
    if let Some(r) = root_id {
        used[r as usize] = true;
    }
    let ids = subtree(src, from);
    let mut map = vec![0u16; max + 1];
    let mut next = 1usize;
    for (i, &id) in ids.iter().enumerate() {
        map[id as usize] = match root_id {
            Some(r) if i == 0 => r,
            _ => {
                while next <= max && used[next] {
                    next += 1;
                }
                if next > max {
                    return None;
                }
                used[next] = true;
                next as u16
            }
        };
    }
    for &id in &ids {
        let n = src.node(id)?;
        let kids = n.kids.iter().map(|&k| map[k as usize]).collect();
        doc.nodes.push(LytNode { id: map[id as usize], word: n.word.clone(), kids, sizes: n.sizes.clone(), params: n.params.clone() });
    }
    sort_nodes(doc);
    Some(map[from as usize])
}
fn free_id(doc: &LytDoc) -> Option<u16> {
    (1..=LYT_ID_MAX).find(|&i| doc.node(i).is_none())
}
// Puts `new` where `old` is: the root, or old's place in its parent's kids (with old's size).
fn replace_in_parent(doc: &mut LytDoc, old: u16, new: u16) {
    if doc.root == old {
        doc.root = new;
    } else if let Some((p, i)) = lyt_parent(doc, old) {
        if let Some(pn) = doc.node_mut(p) {
            pn.kids[i] = new;
        }
    }
}
// A container left with one kid gives its place to it; its frame, caption and padding go to the kid where the kid
// has none of its own.
fn collapse(doc: &mut LytDoc, p: u16) {
    let Some(pn) = doc.node(p) else { return };
    if pn.kids.len() != 1 {
        return;
    }
    let k = pn.kids[0];
    let carry: Vec<(String, String)> = pn.params.iter().filter(|(key, _)| matches!(key.as_str(), "frame" | "caption" | "pad")).cloned().collect();
    replace_in_parent(doc, p, k);
    doc.nodes.retain(|n| n.id != p);
    if let Some(kn) = doc.node_mut(k) {
        for (key, v) in carry {
            if kn.param(&key).is_none() {
                kn.set_param(&key, &v);
            }
        }
    }
}
fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}
// The share weights of a split in lowest terms.
fn reduce_shares(sizes: &mut [LytSize]) {
    let g = sizes.iter().filter_map(|s| if let LytSize::Share(w) = *s { Some(w) } else { None }).fold(0, gcd);
    if g > 1 {
        for s in sizes.iter_mut() {
            if let LytSize::Share(w) = s {
                *w /= g;
            }
        }
    }
}
// The edit made on a copy is taken only when it leaves a description lyt_check takes.
fn commit(doc: &mut LytDoc, d: LytDoc, ret: u16) -> Option<u16> {
    if lyt_check(&d).is_ok() {
        *doc = d;
        Some(ret)
    } else {
        None
    }
}

/// at: where along the node, 1..=9999 of 10000; the new part is a copy of the node. Split along its parent's axis, a
/// kid gets a sibling after it (the two share the kid's size by `at`: a fixed size stays fixed, shares and autos
/// become shares); otherwise the node goes into a new container of `axis` with the copy, by shares in the ratio of
/// `at`. Returns the new part.
pub fn lyt_split(doc: &mut LytDoc, node: u16, axis: LytAxis, at: u32) -> Option<u16> {
    if !(1..=9999).contains(&at) {
        return None;
    }
    let mut d = doc.clone();
    d.node(node)?;
    let copy = copy_subtree(&mut d, doc, node, None)?;
    let parent = lyt_parent(&d, node).filter(|&(p, _)| d.node(p).and_then(|n| n.axis()) == Some(axis));
    match parent {
        Some((p, i)) => {
            let pn = d.node_mut(p)?;
            pn.kids.insert(i + 1, copy);
            if pn.sizes.is_empty() {
                pn.sizes = vec![LytSize::Auto; pn.kids.len() - 1];
            }
            let s = pn.sizes[i];
            let any_share = pn.sizes.iter().any(|s| matches!(s, LytSize::Share(_)));
            let (a, b) = match s {
                LytSize::Mm(v) => {
                    let a = ((v as u64 * at as u64 + 5000) / 10_000) as u32;
                    (LytSize::Mm(a), LytSize::Mm(v - a))
                }
                LytSize::Auto if any_share => (LytSize::Auto, LytSize::Auto),
                _ => {
                    // Autos that split the rest equally (no shares beside them) become shares of 1 first, then every
                    // weight is scaled up so this one divides finely by `at`.
                    if !any_share {
                        for t in pn.sizes.iter_mut() {
                            if *t == LytSize::Auto {
                                *t = LytSize::Share(1);
                            }
                        }
                    }
                    let top = pn.sizes.iter().filter_map(|s| if let LytSize::Share(w) = *s { Some(w) } else { None }).max().unwrap_or(1);
                    let k = (LYT_SHARE_MAX / top).max(1);
                    for t in pn.sizes.iter_mut() {
                        if let LytSize::Share(w) = t {
                            *w *= k;
                        }
                    }
                    let LytSize::Share(w) = pn.sizes[i] else { return None };
                    let a = ((w as u64 * at as u64 + 5000) / 10_000).clamp(1, (w.max(2) - 1) as u64) as u32;
                    (LytSize::Share(a), LytSize::Share(w.saturating_sub(a).max(1)))
                }
            };
            pn.sizes[i] = a;
            pn.sizes.insert(i + 1, b);
            reduce_shares(&mut pn.sizes);
        }
        None => {
            let c = free_id(&d)?;
            let word = if axis == LytAxis::Down { "down" } else { "across" };
            let mut sizes = vec![LytSize::Share(at), LytSize::Share(10_000 - at)];
            reduce_shares(&mut sizes);
            replace_in_parent(&mut d, node, c);
            d.nodes.push(LytNode { id: c, word: word.to_string(), kids: vec![node, copy], sizes, params: Vec::new() });
            sort_nodes(&mut d);
        }
    }
    commit(doc, d, copy)
}

/// Joins node with its next sibling (the previous when it is the last) in a split: node keeps its block and takes
/// both sizes; a split left with one kid gives its place to it. Returns node; None for the root or a repeat's
/// template.
pub fn lyt_merge(doc: &mut LytDoc, node: u16) -> Option<u16> {
    let (p, i) = lyt_parent(doc, node)?;
    let mut d = doc.clone();
    let pn = d.node_mut(p)?;
    pn.axis()?;
    let j = if i + 1 < pn.kids.len() {
        i + 1
    } else if i > 0 {
        i - 1
    } else {
        return None;
    };
    let other = pn.kids[j];
    if !pn.sizes.is_empty() {
        pn.sizes[i] = match (pn.sizes[i], pn.sizes[j]) {
            (LytSize::Mm(a), LytSize::Mm(b)) => LytSize::Mm(a.saturating_add(b).min(LYT_SIZE_MM_MAX)),
            (LytSize::Share(a), LytSize::Share(b)) => LytSize::Share((a + b).min(LYT_SHARE_MAX)),
            (LytSize::Share(a), _) | (_, LytSize::Share(a)) => LytSize::Share(a),
            _ => LytSize::Auto,
        };
        pn.sizes.remove(j);
    }
    pn.kids.remove(j);
    let left = pn.kids.len();
    remove_subtree(&mut d, other);
    if left == 1 {
        collapse(&mut d, p);
    }
    commit(doc, d, node)
}

/// Deletes node's region: its siblings take its room, a split left with one kid gives its place to it (a repeat's
/// template takes its repeat with it). Returns the region to select next; None for the root.
pub fn lyt_remove(doc: &mut LytDoc, node: u16) -> Option<u16> {
    let (mut node, mut pi) = (node, lyt_parent(doc, node)?);
    // (a template is its repeat's whole content: the repeat goes)
    for _ in 0..=LYT_DEPTH_MAX {
        if !doc.node(pi.0)?.is_repeat() {
            break;
        }
        node = pi.0;
        pi = lyt_parent(doc, node)?;
    }
    let (p, i) = pi;
    let mut d = doc.clone();
    let pn = d.node_mut(p)?;
    pn.kids.remove(i);
    if !pn.sizes.is_empty() {
        pn.sizes.remove(i);
    }
    let left = pn.kids.len();
    let select = if left == 0 { p } else { pn.kids[i.min(left - 1)] };
    if left == 0 {
        // (a split that had one kid: a blank region now)
        pn.word = "blank".to_string();
        pn.sizes.clear();
        pn.params.retain(|(k, _)| P_SPLIT.iter().all(|s| s.key != k.as_str()));
    }
    remove_subtree(&mut d, node);
    if left == 1 {
        collapse(&mut d, p);
    }
    commit(doc, d, select)
}

/// Makes node a region of block `word` (a registry block): its kids go, as do the old block's own parameters and its
/// `else`; its frame, caption, padding and unknown keys stay. False (no change) for a word that is no block.
pub fn lyt_set_block(doc: &mut LytDoc, node: u16, word: &str) -> bool {
    if lyt_block(word).is_none() {
        return false;
    }
    let mut d = doc.clone();
    let Some(n) = d.node(node) else { return false };
    let mut drop: Vec<&str> = vec!["else"];
    if let Some(b) = lyt_block(&n.word) {
        drop.extend(b.params.iter().map(|p| p.key));
    }
    if n.axis().is_some() {
        drop.extend(P_SPLIT.iter().map(|p| p.key));
    }
    if n.is_repeat() {
        drop.extend(P_REPEAT.iter().map(|p| p.key));
    }
    let kids = n.kids.clone();
    for k in kids {
        remove_subtree(&mut d, k);
    }
    let Some(n) = d.node_mut(node) else { return false };
    n.kids.clear();
    n.sizes.clear();
    n.params.retain(|(k, _)| !drop.contains(&k.as_str()));
    n.word = word.to_string();
    commit(doc, d, node).is_some()
}

/// The size of node in its split.
pub fn lyt_set_size(doc: &mut LytDoc, node: u16, size: LytSize) -> bool {
    let Some((p, i)) = lyt_parent(doc, node) else { return false };
    let mut d = doc.clone();
    let Some(pn) = d.node_mut(p) else { return false };
    if pn.axis().is_none() || !size_ok(size) {
        return false;
    }
    if pn.sizes.is_empty() {
        pn.sizes = vec![LytSize::Auto; pn.kids.len()];
    }
    pn.sizes[i] = size;
    commit(doc, d, node).is_some()
}

/// The sizes of every kid of split `parent`, in order.
pub fn lyt_set_sizes(doc: &mut LytDoc, parent: u16, sizes: &[LytSize]) -> bool {
    let mut d = doc.clone();
    let Some(pn) = d.node_mut(parent) else { return false };
    if pn.axis().is_none() || sizes.len() != pn.kids.len() || !sizes.iter().all(|&s| size_ok(s)) {
        return false;
    }
    pn.sizes = sizes.to_vec();
    commit(doc, d, parent).is_some()
}

/// replaces node's subtree with a renumbered copy of other's root subtree (mix and match): the copy's root takes
/// node's id and place (its size in its split), the rest free ids. other's head (its name and baked names) is not
/// taken. None (no change) when other is refused or newer, or the result would pass a cap.
pub fn lyt_graft(doc: &mut LytDoc, node: u16, other: &LytDoc) -> Option<u16> {
    if check_tree(other).is_err() || lyt_newer(other) {
        return None;
    }
    let mut d = doc.clone();
    d.node(node)?;
    remove_subtree(&mut d, node);
    let r = copy_subtree(&mut d, other, other.root, Some(node))?;
    commit(doc, d, r)
}

// ---- the page's background and the centered layout (#527) ----

/// An ornamental pattern a page's background may be (drawn by layoutdraw.rs in whole cells, page-wide in phase).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytMotif {
    Quatrefoil,
    Stonework,
    Rosette,
}
/// What a page's background draws: one of the papers (LYT_BACK_PAPERS) or a motif.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytPattern {
    Paper(PaperKind),
    Motif(LytMotif),
}
/// A page's background (head keys back, back.pitch, back.weight, back.clear): shown in every Background region (the
/// block `blank`) and in a centered layout's margins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LytBack {
    pub pattern: LytPattern,
    /// hundredths of a mm, 0 = the pattern's own (already clamped to the pattern's range)
    pub pitch: u32,
    /// 0 light, 1 normal, 2 strong
    pub weight: u8,
    /// hundredths of a mm kept free of the pattern around every region that hides it
    pub clear: u32,
}
/// The papers a background may be: the ruled ones without their margin line (it would cross a centered layout).
pub const LYT_BACK_PAPERS: [PaperKind; 10] =
    [PAPER_DOTS, PAPER_GRID, PAPER_RETICLE, PAPER_NARROW_NM, PAPER_MEDIUM_NM, PAPER_WIDE_NM, PAPER_SEYES, PAPER_ISO, PAPER_HEX, PAPER_MUSIC];
/// The motifs and their words (the `back` key's value).
pub const LYT_MOTIFS: [(LytMotif, &str); 3] = [(LytMotif::Quatrefoil, "quatrefoil"), (LytMotif::Stonework, "stonework"), (LytMotif::Rosette, "rosette")];
/// back.clear's default, hundredths of a mm
pub const LYT_BACK_CLEAR: u32 = 200;
const BACK_WEIGHTS: [&str; 3] = ["light", "normal", "strong"];

/// The range a background's own spacing may take (hundredths of a mm), None for a pattern that takes none (isometric,
/// hexagon, sheet music: always drawn as on a page of its own).
pub fn lyt_back_pitch_range(p: LytPattern) -> Option<(u32, u32)> {
    match p {
        LytPattern::Motif(_) => Some((600, 2000)),
        LytPattern::Paper(k) => match k {
            PAPER_DOTS | PAPER_GRID | PAPER_RETICLE => Some((300, 1500)),
            PAPER_NARROW_NM | PAPER_MEDIUM_NM | PAPER_WIDE_NM => Some((500, 1500)),
            PAPER_SEYES => Some((600, 1200)),
            _ => None,
        },
    }
}

/// The `back` value of a pattern: a paper's decimal value or a motif's word.
pub fn lyt_back_word(p: LytPattern) -> String {
    match p {
        LytPattern::Paper(k) => k.0.to_string(),
        LytPattern::Motif(m) => LYT_MOTIFS.iter().find(|(x, _)| *x == m).map_or("", |(_, w)| *w).to_string(),
    }
}

/// The pattern a `back` value names, None for none: Blank (4), a paper no background takes, a word this build lacks.
pub fn lyt_back_pattern(v: &str) -> Option<LytPattern> {
    if let Some((m, _)) = LYT_MOTIFS.iter().find(|(_, w)| *w == v) {
        return Some(LytPattern::Motif(*m));
    }
    let k = PaperKind(dec_u32(v)?);
    LYT_BACK_PAPERS.contains(&k).then_some(LytPattern::Paper(k))
}

/// the page's background; None for none (absent, Blank, or a value this build does not know). A pitch out of its
/// range reads as the pattern's own (0), a weight this build lacks as normal, a clear out of 0..=1000 as its default.
pub fn lyt_back(doc: &LytDoc) -> Option<LytBack> {
    let pattern = lyt_back_pattern(doc.head("back")?)?;
    let pitch = match (doc.head("back.pitch").and_then(dec_u32), lyt_back_pitch_range(pattern)) {
        (Some(v), Some((lo, hi))) if (lo..=hi).contains(&v) => v,
        _ => 0,
    };
    let weight = match (doc.head("back.weight"), lyt_back_pitch_range(pattern)) {
        (Some(w), Some(_)) => BACK_WEIGHTS.iter().position(|x| *x == w).unwrap_or(1) as u8,
        _ => 1,
    };
    let clear = doc.head("back.clear").and_then(dec_u32).filter(|&v| v <= 1000).unwrap_or(LYT_BACK_CLEAR);
    Some(LytBack { pattern, pitch, weight, clear })
}

/// writes (or, for None, removes) back, back.pitch, back.weight, back.clear; defaults are not written (a pitch 0, the
/// weight normal, the clear 2 mm)
pub fn lyt_set_back(doc: &mut LytDoc, back: Option<LytBack>) {
    for k in ["back", "back.pitch", "back.weight", "back.clear"] {
        doc.remove_head(k);
    }
    let Some(b) = back else { return };
    doc.set_head("back", &lyt_back_word(b.pattern));
    if b.pitch > 0 {
        doc.set_head("back.pitch", &b.pitch.to_string());
    }
    if b.weight != 1 {
        doc.set_head("back.weight", BACK_WEIGHTS[(b.weight as usize).min(2)]);
    }
    if b.clear != LYT_BACK_CLEAR {
        doc.set_head("back.clear", &b.clear.min(1000).to_string());
    }
}

/// The regions of a centered page's skeleton: `root` is `down[top | middle | bottom]`, `middle` is `across[left |
/// center | right]` (left and right as written: a mirrored page draws them the other way round), `center` carries
/// role=center.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LytFrame {
    pub root: u16,
    pub middle: u16,
    pub center: u16,
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
}

/// The skeleton when doc's root has its shape: a `down` of 3 kids whose kid 1 is an `across` of 3 kids whose kid 1
/// has role=center. Anything else is not centered (it still draws as it is).
pub fn lyt_frame_of(doc: &LytDoc) -> Option<LytFrame> {
    let r = doc.node(doc.root)?;
    if r.word != "down" || r.kids.len() != 3 {
        return None;
    }
    let m = doc.node(r.kids[1])?;
    if m.word != "across" || m.kids.len() != 3 {
        return None;
    }
    let c = doc.node(m.kids[1])?;
    (c.param("role") == Some("center")).then_some(LytFrame {
        root: r.id,
        middle: m.id,
        center: c.id,
        top: r.kids[0],
        bottom: r.kids[2],
        left: m.kids[0],
        right: m.kids[2],
    })
}

/// the root put in the center of a new skeleton (80%: shares 1:8:1 both ways), with frame=thin when it had no frame,
/// role=center; head side and bottom 0. None (no change) when already centered or when six more nodes pass a cap.
pub fn lyt_frame_wrap(doc: &mut LytDoc) -> Option<LytFrame> {
    if lyt_frame_of(doc).is_some() || doc.nodes.len() + 6 > LYT_NODES_MAX {
        return None;
    }
    let mut d = doc.clone();
    let old = d.root;
    let mut ids = Vec::with_capacity(6);
    for i in 1..=LYT_ID_MAX {
        if ids.len() == 6 {
            break;
        }
        if d.node(i).is_none() {
            ids.push(i);
        }
    }
    let &[root, middle, top, bottom, left, right] = ids.as_slice() else { return None };
    let n = d.node_mut(old)?;
    n.set_param("role", "center");
    if matches!(n.param("frame"), None | Some("none")) {
        n.set_param("frame", "thin");
    }
    let three = |a, b, c| vec![LytSize::Share(a), LytSize::Share(b), LytSize::Share(c)];
    let blank = |id| LytNode { id, word: "blank".to_string(), ..Default::default() };
    d.nodes.push(LytNode { id: root, word: "down".to_string(), kids: vec![top, middle, bottom], sizes: three(1, 8, 1), params: Vec::new() });
    d.nodes.push(LytNode { id: middle, word: "across".to_string(), kids: vec![left, old, right], sizes: three(1, 8, 1), params: Vec::new() });
    for id in [top, bottom, left, right] {
        d.nodes.push(blank(id));
    }
    sort_nodes(&mut d);
    d.root = root;
    d.set_head("side", "0");
    d.set_head("bottom", "0");
    commit(doc, d, root)?;
    lyt_frame_of(doc)
}

/// the center becomes the root again (role removed, its frame kept), the skeleton and the margins' contents go;
/// head side and bottom back to their default (5 mm) when they are 0. False when not centered.
pub fn lyt_frame_unwrap(doc: &mut LytDoc) -> bool {
    let Some(f) = lyt_frame_of(doc) else { return false };
    let mut d = doc.clone();
    for m in [f.top, f.bottom, f.left, f.right] {
        remove_subtree(&mut d, m);
    }
    d.nodes.retain(|n| n.id != f.root && n.id != f.middle);
    d.root = f.center;
    if let Some(n) = d.node_mut(f.center) {
        n.remove_param("role");
    }
    for k in ["side", "bottom"] {
        if d.head(k) == Some("0") {
            d.remove_head(k);
        }
    }
    commit(doc, d, f.center).is_some()
}

/// margins as proportions: the shares (margin, center, margin) of each split, e.g. (1, 8, 1) both ways for 80%
pub fn lyt_frame_set_shares(doc: &mut LytDoc, down: (u32, u32, u32), across: (u32, u32, u32)) -> bool {
    let Some(f) = lyt_frame_of(doc) else { return false };
    let s = |t: (u32, u32, u32)| {
        let mut v = vec![LytSize::Share(t.0), LytSize::Share(t.1), LytSize::Share(t.2)];
        reduce_shares(&mut v);
        v
    };
    let mut d = doc.clone();
    lyt_set_sizes(&mut d, f.root, &s(down)) && lyt_set_sizes(&mut d, f.middle, &s(across)) && commit(doc, d, f.root).is_some()
}

/// margins in hundredths of a mm (Fixed), the center flexible
pub fn lyt_frame_set_margins(doc: &mut LytDoc, top: u32, bottom: u32, left: u32, right: u32) -> bool {
    let Some(f) = lyt_frame_of(doc) else { return false };
    let s = |a: u32, b: u32| vec![LytSize::Mm(a), LytSize::Share(1), LytSize::Mm(b)];
    let mut d = doc.clone();
    lyt_set_sizes(&mut d, f.root, &s(top, bottom)) && lyt_set_sizes(&mut d, f.middle, &s(left, right)) && commit(doc, d, f.root).is_some()
}

/// The center sized by its shape at a w x h page (the sheet's page): its width 80% of the solved page's, its height
/// that width times num / den (Square 1 / 1, Landscape 3 / 4), both scaled down to fit 90% of the page's height, the
/// margins equal either side; written as shares in px (reduced), so the shape is exact at this size and keeps its
/// proportions on others. False when not centered or for a shape of 0.
pub fn lyt_frame_set_aspect(doc: &mut LytDoc, w: i32, h: i32, dpi: f32, num: u32, den: u32) -> bool {
    if lyt_frame_of(doc).is_none() || num == 0 || den == 0 {
        return false;
    }
    let a = lyt_solve(doc, &LytVars::default(), w, h, dpi).page;
    if a.w < 4 || a.h < 4 {
        return false;
    }
    let mut cw = a.w as i64 * 8 / 10;
    let mut ch = cw * num as i64 / den as i64;
    let most = a.h as i64 * 9 / 10;
    if ch > most {
        ch = most;
        cw = ch * den as i64 / num as i64;
    }
    let (cw, ch) = (cw.clamp(1, a.w as i64 - 2), ch.clamp(1, a.h as i64 - 2));
    let (mx, my) = (a.w as i64 - cw, a.h as i64 - ch);
    let (l, t) = (mx / 2, my / 2);
    let share = |v: i64| (v.clamp(1, LYT_SHARE_MAX as i64)) as u32;
    lyt_frame_set_shares(doc, (share(t), share(ch), share(my - t)), (share(l), share(cw), share(mx - l)))
}

/// What the center's size reads as at a w x h page: "" when not centered; "90%", "80%", "70%" for those shares both
/// ways; "square" and "landscape" for a center of that shape within 2 px; else "custom".
pub fn lyt_frame_size_name(doc: &LytDoc, w: i32, h: i32, dpi: f32) -> &'static str {
    let Some(f) = lyt_frame_of(doc) else { return "" };
    let shares = |id: u16| -> Option<(u32, u32, u32)> {
        let n = doc.node(id)?;
        let mut v = n.sizes.clone();
        reduce_shares(&mut v);
        match v.as_slice() {
            [LytSize::Share(a), LytSize::Share(b), LytSize::Share(c)] => Some((*a, *b, *c)),
            _ => None,
        }
    };
    let (dn, ac) = (shares(f.root), shares(f.middle));
    for (t, name) in [((1, 18, 1), "90%"), ((1, 8, 1), "80%"), ((3, 14, 3), "70%")] {
        if dn == Some(t) && ac == Some(t) {
            return name;
        }
    }
    let g = lyt_solve(doc, &LytVars::default(), w, h, dpi);
    if let Some(b) = g.boxes.iter().find(|b| b.node == f.center) {
        let (cw, ch) = (b.rect.w as i64, b.rect.h as i64);
        if cw > 0 && (cw - ch).abs() <= 2 {
            return "square";
        }
        if cw > 0 && (cw * 3 - ch * 4).abs() <= 8 {
            return "landscape";
        }
    }
    "custom"
}

/// as lyt_split, but always into a new container in node's place, whatever its parent's axis; node's size in its
/// parent, and its role, frame, caption and pad, go to the new container (a skeleton region split stays one region
/// of the skeleton). The new part is a copy of node (without those keys). Returns the new part.
pub fn lyt_split_inside(doc: &mut LytDoc, node: u16, axis: LytAxis, at: u32) -> Option<u16> {
    if !(1..=9999).contains(&at) {
        return None;
    }
    let mut d = doc.clone();
    let c = free_id(&d)?;
    let n = d.node_mut(node)?;
    let moved: Vec<(String, String)> = n.params.iter().filter(|(k, _)| matches!(k.as_str(), "role" | "frame" | "caption" | "pad")).cloned().collect();
    n.params.retain(|(k, _)| !matches!(k.as_str(), "role" | "frame" | "caption" | "pad"));
    // (the container's id is taken before the copy's: the copy takes the lowest id free after it)
    d.nodes.push(LytNode { id: c, word: "blank".to_string(), ..Default::default() });
    let src = d.clone();
    let copy = copy_subtree(&mut d, &src, node, None)?;
    replace_in_parent(&mut d, node, c);
    let mut sizes = vec![LytSize::Share(at), LytSize::Share(10_000 - at)];
    reduce_shares(&mut sizes);
    let cn = d.node_mut(c)?;
    cn.word = if axis == LytAxis::Down { "down" } else { "across" }.to_string();
    cn.kids = vec![node, copy];
    cn.sizes = sizes;
    for (k, v) in moved {
        cn.set_param(&k, &v);
    }
    commit(doc, d, copy)
}

// ---- the tabs' words and a page's own date (#527) ----

/// The word a Tabs block's Index tab (`which` "index") or Year tab ("year") prints when it is not given a date's
/// year: the node's own word (index.text, year.text) when it has one, else the head's baked word, else the English.
pub fn lyt_tab_word(doc: &LytDoc, node: u16, which: &str) -> String {
    let (key, head, english) = if which == "year" { ("year.text", "names.year", "Year") } else { ("index.text", "names.index", "Index") };
    let own = doc.node(node).and_then(|n| n.param(key)).map(str::trim).unwrap_or("");
    if !own.is_empty() {
        return own.to_string();
    }
    match doc.head(head).map(str::trim) {
        Some(w) if !w.is_empty() => w.to_string(),
        _ => english.to_string(),
    }
}

/// A page's bindings with its own date: `vars` with date=`day` (anything else kept), for a page made from a custom
/// layout (the day it was added) and for the builder's preview (a sample date, so a placeholder shows what it will
/// print). A date already bound is kept.
pub fn lyt_vars_dated(vars: &LytVars, day: CivilDate) -> LytVars {
    let mut v = vars.clone();
    if v.date().is_none() {
        v.set("date", &civil_text(day));
    }
    v
}

// ---- geometry ----

/// hundredths of a mm to px: (hmm * dpi_m + 1_270_000) / 2_540_000 (floor) with dpi_m the dpi in thousandths,
/// rounded once: no float in the layout itself, so every target gives the same pixels.
pub fn lyt_mm_px(hmm: i64, dpi: f32) -> i32 {
    let dpi_m = (dpi * 1000.0).round() as i64;
    (hmm as i128 * dpi_m as i128 + 1_270_000).div_euclid(2_540_000).clamp(i32::MIN as i128, i32::MAX as i128) as i32
}

// total split by weight with largest-remainder rounding (ties to the earlier); weights all 0 split equally.
fn largest_remainder(total: i64, weights: &[i64]) -> Vec<i64> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let total = total.max(0);
    let ones = vec![1i64; n];
    let w: &[i64] = if weights.iter().all(|&x| x <= 0) { &ones } else { weights };
    let sum: i128 = w.iter().map(|&x| x.max(0) as i128).sum();
    let mut out = vec![0i64; n];
    let mut rem: Vec<(i128, usize)> = Vec::with_capacity(n);
    let mut given = 0i64;
    for i in 0..n {
        let p = total as i128 * w[i].max(0) as i128;
        out[i] = (p / sum) as i64;
        given += out[i];
        rem.push((p % sum, i));
    }
    // (largest remainder first; equal ones in order, as they were pushed)
    lyt_sort_by(&mut rem, |a, b| a.0 > b.0);
    for &(_, i) in rem.iter().take((total - given).max(0) as usize) {
        out[i] += 1;
    }
    out
}

// A split's kids' lengths along its axis in avail px (sizes as written, mins the kids' comfortable minimums in px),
// and which of them are cramped: fixed sizes and auto minimums first (shrunk proportionally when they do not fit,
// the shares then getting nothing); the rest to the shares by weight, else to the autos equally, else to the fixed
// kids in proportion.
fn distribute(avail: i64, sizes: &[LytSize], mins: &[i64], dpi: f32) -> (Vec<i64>, Vec<bool>) {
    let k = sizes.len();
    let mut base = vec![0i64; k];
    let mut share = vec![0i64; k];
    for i in 0..k {
        match sizes[i] {
            LytSize::Mm(v) => base[i] = lyt_mm_px(v as i64, dpi).max(0) as i64,
            LytSize::Auto => base[i] = mins[i].max(0),
            LytSize::Share(w) => share[i] = w as i64,
        }
    }
    let fixed: i64 = base.iter().sum();
    let mut cramped = vec![false; k];
    if fixed > avail {
        let lens = largest_remainder(avail, &base);
        for i in 0..k {
            cramped[i] = share[i] > 0 || lens[i] < base[i];
        }
        return (lens, cramped);
    }
    let rest = avail - fixed;
    let weights: Vec<i64> = if share.iter().any(|&w| w > 0) {
        share
    } else if sizes.contains(&LytSize::Auto) {
        sizes.iter().map(|s| (*s == LytSize::Auto) as i64).collect()
    } else {
        base.clone()
    };
    let add = largest_remainder(rest, &weights);
    ((0..k).map(|i| base[i] + add[i]).collect(), cramped)
}

// What a repeat's cell stands for: its date (a dated repeat with a date to count from), else for an undated one
// the weekday or month it still knows from the week's start or the span's start.
#[derive(Clone, Copy, Default)]
struct Cell {
    date: Option<CivilDate>,
    wday: Option<u8>,
    mnum: Option<u8>,
}

fn first_of(y: i32, m: u8) -> CivilDate {
    CivilDate { y, m, d: 1 }
}

// The cells of repeat n counted from `base` (the page's date or its enclosing cell's): count cells of nothing, or
// each day, week or month of the page's week, month or year (12 months from the bindings' `start`, else from
// January), an explicit count taking at most that many. At most LYT_REPEAT_MAX.
fn repeat_cells(doc: &LytDoc, n: &LytNode, base: Option<CivilDate>, vars: &LytVars, ws: u8) -> Vec<Cell> {
    let cap = LYT_REPEAT_MAX as usize;
    let count = n.param("count").and_then(dec_u32).filter(|&c| (1..=LYT_REPEAT_MAX).contains(&c)).map(|c| c as usize);
    let each = lyt_param(doc, n.id, "each");
    let from = lyt_param(doc, n.id, "from");
    let take = count.unwrap_or(cap).min(cap);
    let mut out: Vec<Cell> = Vec::new();
    if each == "none" {
        out.resize(count.unwrap_or(7), Cell::default());
        return out;
    }
    let start = match from {
        "year" => vars.get("start").and_then(civil_parse_month).map(|(y, m)| first_of(y, m)).or(base.map(|d| first_of(d.y, 1))),
        "month" => base.map(|d| first_of(d.y, d.m)),
        "week" => base.map(|d| civil_week_start(d, ws)),
        _ => base,
    };
    if let Some(s) = start {
        // The span's end (exclusive), or none: `count` units from s.
        let end = match from {
            "week" => Some(civil_add_days(s, 7)),
            "month" => Some(civil_add_days(s, civil_days_in_month(s.y, s.m) as i64)),
            "year" => {
                let (y, m) = civil_add_months(s.y, s.m, 12);
                Some(first_of(y, m))
            }
            _ => None,
        };
        let limit = if end.is_some() { take } else { count.unwrap_or(7) };
        let mut d = match each {
            "week" => civil_week_start(s, ws),
            "month" => first_of(s.y, s.m),
            _ => s,
        };
        while out.len() < limit && end.is_none_or(|e| d < e) {
            out.push(Cell { date: Some(d), ..Default::default() });
            let next = match each {
                "week" => civil_add_days(d, 7),
                "month" => {
                    let (y, m) = civil_add_months(d.y, d.m, 1);
                    first_of(y, m)
                }
                _ => civil_add_days(d, 1),
            };
            if next <= d {
                break; // (the calendar's end)
            }
            d = next;
        }
        return out;
    }
    // Undated: the counts of a typical span, weekday cells in the week's order, month cells from the start's month.
    let natural = match (each, from) {
        ("day", "week") => 7,
        ("day", "month") => 31,
        ("day", "year") => cap,
        ("week", "month") => 6,
        ("week", "year") => 53,
        ("month", "year") => 12,
        ("week", "week") | ("month", "month") | ("month", "week") => 1,
        _ => count.unwrap_or(7),
    };
    let m0 = vars.get("start").and_then(civil_parse_month).map_or(1, |(_, m)| m);
    for i in 0..natural.min(take) {
        let mut c = Cell::default();
        if (each, from) == ("day", "week") {
            c.wday = Some(((ws as usize + i) % 7) as u8);
        }
        if (each, from) == ("month", "year") {
            c.mnum = Some(((m0 as usize - 1 + i) % 12 + 1) as u8);
        }
        out.push(c);
    }
    out
}

// The comfortable minimum of a block node, hundredths of a mm (a tabs block's 8 mm both ways here: it turns to fit).
fn block_min(n: &LytNode) -> (u32, u32) {
    match lyt_block_of(n) {
        Some(b) if b.word == "tabs" => (800, 800),
        Some(b) => (b.min_w, b.min_h),
        None => (500, 500),
    }
}

struct Solve<'a> {
    doc: &'a LytDoc,
    vars: &'a LytVars,
    dpi: f32,
    ws: u8,
    mirror: bool,
    /// index + 1 of each id's node
    at: Vec<u16>,
    /// each drawn node's comfortable minimum, hundredths of a mm
    mins: Vec<(u32, u32)>,
}

impl<'a> Solve<'a> {
    fn node(&self, id: u16) -> Option<&'a LytNode> {
        let doc: &'a LytDoc = self.doc;
        let i = *self.at.get(id as usize)?;
        (i > 0).then(|| &doc.nodes[i as usize - 1])
    }
    fn num(&self, id: u16, key: &str) -> i64 {
        dec_i64(lyt_param(self.doc, id, key)).unwrap_or(0)
    }
    fn px(&self, hmm: i64) -> i32 {
        lyt_mm_px(hmm, self.dpi)
    }
    // Every drawn node's minimum, kids before parents (an explicit stack; the tree is checked).
    fn compute_mins(&mut self) {
        let mut mins = vec![(0u32, 0u32); LYT_ID_MAX as usize + 1];
        let mut st = vec![(self.doc.root, false)];
        while let Some((id, done)) = st.pop() {
            let Some(n) = self.node(id) else { continue };
            let kids: &[u16] = if n.is_container() { &n.kids } else { &[] };
            if !done && !kids.is_empty() {
                st.push((id, true));
                st.extend(kids.iter().map(|&k| (k, false)));
                continue;
            }
            let gap = self.num(id, "gap").max(0) as u32;
            let gaps = |c: usize| gap.saturating_mul(c.saturating_sub(1) as u32);
            let (mut w, mut h) = match n.word.as_str() {
                "down" | "across" => {
                    let down = n.word == "down";
                    let (mut along, mut across) = (gaps(kids.len()), 0u32);
                    for (i, &k) in kids.iter().enumerate() {
                        let (kw, kh) = mins[k as usize];
                        let (ka, kc) = if down { (kh, kw) } else { (kw, kh) };
                        let a = match n.sizes.get(i) {
                            Some(LytSize::Mm(v)) => *v,
                            _ => ka,
                        };
                        along = along.saturating_add(a);
                        across = across.max(kc);
                    }
                    if down {
                        (across, along)
                    } else {
                        (along, across)
                    }
                }
                "repeat" => {
                    let cells = repeat_cells(self.doc, n, None, self.vars, self.ws).len().max(1);
                    let cols = (self.num(id, "cols").max(1) as usize).min(cells);
                    let rows = cells.div_ceil(cols);
                    let (tw, th) = kids.first().map_or((0, 0), |&k| mins[k as usize]);
                    (tw.saturating_mul(cols as u32).saturating_add(gaps(cols)), th.saturating_mul(rows as u32).saturating_add(gaps(rows)))
                }
                _ => block_min(n),
            };
            let pad = self.num(id, "pad").max(0) as u32 * 2;
            w = w.saturating_add(pad);
            h = h.saturating_add(pad);
            if !lyt_param(self.doc, id, "caption").is_empty() {
                h = h.saturating_add(CAPTION_HMM as u32);
            }
            mins[id as usize] = (w, h);
        }
        self.mins = mins;
    }
    // rect less the frame, the padding and the caption's strip
    fn content(&self, id: u16, r: Rect) -> Rect {
        let frame = lyt_frame_inset(lyt_param(self.doc, id, "frame"), self.dpi);
        let inset = frame + self.px(self.num(id, "pad"));
        let mut c = Rect { x: r.x + inset, y: r.y + inset, w: (r.w - 2 * inset).max(0), h: (r.h - 2 * inset).max(0) };
        if !lyt_param(self.doc, id, "caption").is_empty() {
            let cap = self.px(CAPTION_HMM).min(c.h);
            c.y += cap;
            c.h -= cap;
        }
        if c.w == 0 || c.h == 0 {
            c.x = c.x.min(r.x + r.w);
            c.y = c.y.min(r.y + r.h);
        }
        c
    }
}

/// a caption's strip, hundredths of a mm
const CAPTION_HMM: i64 = 600;

/// How far a frame style keeps a region's content in from its edge, px at dpi: thin thick(2), heavy thick(5), double
/// two thick(2) lines 1.2 mm apart, dashed thick(2), corners thick(3), ornate thick(3) and 3 mm (its corner rings,
/// 1.5 mm in radius 1.6 mm in from each edge, clear the content); none and a style this build lacks 0.
pub fn lyt_frame_inset(style: &str, dpi: f32) -> i32 {
    let t = |p: f32| crate::paper::thick(p, dpi);
    match style {
        "thin" | "dashed" => t(2.0),
        "heavy" => t(5.0),
        "double" => 2 * t(2.0) + lyt_mm_px(120, dpi),
        "corners" => t(3.0),
        "ornate" => t(3.0) + lyt_mm_px(300, dpi),
        _ => 0,
    }
}

struct Job {
    id: u16,
    r: Rect,
    depth: u8,
    cell: u16,
    date: Option<CivilDate>,
}

/// The layout on a w x h page at dpi (2.4): the page rect inside the margins, a box for every drawn node and repeat
/// cell (parents before kids, level by level; at most LYT_CELLS_MAX, the deepest past it dropped and their nodes
/// cramped), the dividers between kids of every split, and the nodes under their block's comfortable minimum. A
/// description lyt_check refuses, or a newer one, has no boxes (it draws white).
pub fn lyt_solve(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> LytGeom {
    let margin = |key: &str, def: i64| doc.head(key).and_then(dec_u32).filter(|&v| v <= 10_000).map_or(def, |v| v as i64);
    let (top, side, bottom) = (lyt_mm_px(margin("top", 1200), dpi), lyt_mm_px(margin("side", 500), dpi), lyt_mm_px(margin("bottom", 500), dpi));
    let (w, h) = (w.max(0), h.max(0));
    let page = Rect { x: side.min(w), y: top.min(h), w: (w - 2 * side).max(0), h: (h - top - bottom).max(0) };
    let mut g = LytGeom { page, ..Default::default() };
    if check_tree(doc).is_err() || lyt_newer(doc) {
        return g;
    }
    let mut at = vec![0u16; LYT_ID_MAX as usize + 1];
    for (i, n) in doc.nodes.iter().enumerate() {
        at[n.id as usize] = i as u16 + 1;
    }
    let mut s = Solve { doc, vars, dpi, ws: week_start_of(doc), mirror: doc.head("mirror") == Some("1"), at, mins: Vec::new() };
    s.compute_mins();
    let mut cramped = vec![false; LYT_ID_MAX as usize + 1];
    let mut q = std::collections::VecDeque::new();
    q.push_back(Job { id: doc.root, r: page, depth: 0, cell: 0, date: vars.date() });
    while let Some(j) = q.pop_front() {
        let Some(n) = s.node(j.id) else { continue };
        let content = s.content(j.id, j.r);
        g.boxes.push(LytBox { node: j.id, rect: j.r, content, cell: j.cell, date: j.date, depth: j.depth });
        let mut kids: Vec<Job> = Vec::new();
        match n.word.as_str() {
            "down" | "across" => {
                let axis = n.axis().unwrap_or(LytAxis::Down);
                let k = n.kids.len();
                let ext = if axis == LytAxis::Down { content.h } else { content.w };
                let mut gap = s.px(s.num(j.id, "gap")).max(0);
                if k > 1 && gap * (k as i32 - 1) > ext {
                    gap = ext / (k as i32 - 1);
                }
                let avail = (ext - gap * (k as i32 - 1)).max(0) as i64;
                let sizes: Vec<LytSize> = if n.sizes.len() == k { n.sizes.clone() } else { vec![LytSize::Auto; k] };
                let mins: Vec<i64> = n
                    .kids
                    .iter()
                    .map(|&c| {
                        let (mw, mh) = s.mins[c as usize];
                        s.px(if axis == LytAxis::Down { mh } else { mw } as i64) as i64
                    })
                    .collect();
                let (lens, shrunk) = distribute(avail, &sizes, &mins, dpi);
                let order: Vec<usize> = if axis == LytAxis::Across && s.mirror { (0..k).rev().collect() } else { (0..k).collect() };
                let mut pos = if axis == LytAxis::Down { content.y } else { content.x };
                let mut prev: Option<usize> = None;
                for &i in &order {
                    if let Some(p) = prev {
                        let (from, to) = if axis == LytAxis::Down { (content.x, content.x + content.w) } else { (content.y, content.y + content.h) };
                        g.dividers.push(LytDivider { parent: j.id, index: p.min(i) as u16, axis, at: pos - gap + gap / 2, from, to });
                    }
                    let len = lens[i] as i32;
                    let r = if axis == LytAxis::Down {
                        Rect { x: content.x, y: pos, w: content.w, h: len }
                    } else {
                        Rect { x: pos, y: content.y, w: len, h: content.h }
                    };
                    if shrunk[i] {
                        cramped[n.kids[i] as usize] = true;
                    }
                    kids.push(Job { id: n.kids[i], r, depth: j.depth + 1, cell: j.cell, date: j.date });
                    pos += len + gap;
                    prev = Some(i);
                }
            }
            "repeat" => {
                let cells = repeat_cells(doc, n, j.date, vars, s.ws);
                let cnt = cells.len();
                if cnt > 0 {
                    let cols = (s.num(j.id, "cols").max(1) as usize).min(cnt);
                    let rows = cnt.div_ceil(cols);
                    let mut gap = s.px(s.num(j.id, "gap")).max(0);
                    let most = (cols.max(rows) - 1) as i32;
                    if most > 0 && gap * most > content.w.min(content.h) {
                        gap = content.w.min(content.h) / most;
                    }
                    let cw = largest_remainder((content.w - gap * (cols as i32 - 1)) as i64, &vec![1; cols]);
                    let rh = largest_remainder((content.h - gap * (rows as i32 - 1)) as i64, &vec![1; rows]);
                    let (mut xs, mut ys) = (vec![content.x; cols], vec![content.y; rows]);
                    for c in 1..cols {
                        xs[c] = xs[c - 1] + cw[c - 1] as i32 + gap;
                    }
                    for r in 1..rows {
                        ys[r] = ys[r - 1] + rh[r - 1] as i32 + gap;
                    }
                    for (i, cell) in cells.iter().enumerate() {
                        let (c, r) = (i % cols, i / cols);
                        let rect = Rect { x: xs[c], y: ys[r], w: cw[c] as i32, h: rh[r] as i32 };
                        kids.push(Job { id: n.kids[0], r: rect, depth: j.depth + 1, cell: i as u16 + 1, date: cell.date.or(j.date) });
                    }
                }
            }
            _ => {
                // A block (or a word this build lacks, drawn as its `else` or white): under its comfortable minimum?
                let (mut mw, mut mh) = block_min(n);
                if lyt_block_of(n).is_some_and(|b| b.word == "tabs") {
                    (mw, mh) = if content.w < content.h { (800, 4000) } else { (4000, 800) };
                }
                if content.w < s.px(mw as i64) || content.h < s.px(mh as i64) {
                    cramped[j.id as usize] = true;
                }
            }
        }
        for kj in kids {
            if g.boxes.len() + q.len() >= LYT_CELLS_MAX {
                cramped[kj.id as usize] = true;
                continue;
            }
            q.push_back(kj);
        }
    }
    // (in the order of their first boxes; a node dropped with no box at all last)
    let mut listed = vec![false; LYT_ID_MAX as usize + 1];
    for b in &g.boxes {
        if cramped[b.node as usize] && !std::mem::replace(&mut listed[b.node as usize], true) {
            g.cramped.push(b.node);
        }
    }
    for (id, &c) in cramped.iter().enumerate() {
        if c && !listed[id] {
            g.cramped.push(id as u16);
        }
    }
    g
}

/// The bindings a box's text is expanded with: the page's, with `i` (its cell, 1-based, in a repeat) and `date`
/// (its date); in an undated repeat whose cells still stand for a weekday or a month, `wday` (0 Monday .. 6) or
/// `mnum` (1 .. 12), which {weekday}, {wd}, {w1}, {month}, {mon} and {m} read when there is no date.
pub fn lyt_box_vars(doc: &LytDoc, vars: &LytVars, b: &LytBox) -> LytVars {
    let mut v = vars.clone();
    if b.cell > 0 {
        v.set("i", &b.cell.to_string());
    }
    if let Some(d) = b.date {
        v.set("date", &civil_text(d));
        return v;
    }
    if b.cell == 0 {
        return v;
    }
    let mut at = b.node;
    for _ in 0..=LYT_DEPTH_MAX {
        let Some((p, _)) = lyt_parent(doc, at) else { break };
        if let Some(pn) = doc.node(p).filter(|n| n.is_repeat()) {
            if let Some(c) = repeat_cells(doc, pn, None, vars, week_start_of(doc)).get(b.cell as usize - 1) {
                if let Some(w) = c.wday {
                    v.set("wday", &w.to_string());
                }
                if let Some(m) = c.mnum {
                    v.set("mnum", &m.to_string());
                }
            }
            break;
        }
        at = p;
    }
    v
}

/// the deepest box holding (x, y): a repeat cell's boxes are its template's nodes
pub fn lyt_hit(g: &LytGeom, x: i32, y: i32) -> Option<u16> {
    let mut best: Option<&LytBox> = None;
    for b in &g.boxes {
        if rect_contains(b.rect, x, y) && best.is_none_or(|c| b.depth >= c.depth) {
            best = Some(b);
        }
    }
    best.map(|b| b.node)
}

/// the divider within slop px of (x, y), the nearest (the deeper of two as near): its index in g.dividers
pub fn lyt_divider_at(g: &LytGeom, x: i32, y: i32, slop: i32) -> Option<usize> {
    let mut best: Option<(i32, usize)> = None;
    for (i, d) in g.dividers.iter().enumerate() {
        let (along, across) = if d.axis == LytAxis::Down { (x, y) } else { (y, x) };
        if along < d.from - slop || along > d.to + slop {
            continue;
        }
        let dist = (across - d.at).abs();
        if dist <= slop && best.is_none_or(|(b, _)| dist <= b) {
            best = Some((dist, i));
        }
    }
    best.map(|b| b.1)
}

// ---- page identity ----

/// what a layout page's paper drawing depends on: 0 for a page whose paper is not a layout (paper_is_layout false);
/// else FNV-1a 64 (the lyt_key basis) over the value's 4 LE bytes, p.nb's bytes, and p.tail whole (it holds the
/// `lout` chunk: layout and bindings). Never 0 for a layout page (0 maps to 1). The editor's paper cache key
/// (1.4); cheap: no parse.
pub fn lyt_page_key(p: &Page) -> u64 {
    if !paper_is_layout(p.paper) {
        return 0;
    }
    let h = fnv(fnv(fnv(FNV_BASIS, &p.paper.0.to_le_bytes()), p.nb.as_bytes()), &p.tail);
    h.max(1)
}
