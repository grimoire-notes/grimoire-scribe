//! profilefile.rs: the owner's profile as it is kept (issue #659; docs/FORMAT.md, The profile): the folder root/profile/,
//! which holds a text, profile.ini, and beside it the parts that are pictures and ink, each a copy of its own.
//!
//! - What the page shows is in the folder and nowhere else: a work or a sticker taken away where it came from is still on
//!   the page. The one thing that points out of it, which notebooks stand on the shelf, is in local.ini, which is this
//!   device's own business; the page itself has only their titles.
//! - Every byte is read as if a stranger had written it: plain files only, each within its cap and all of them within
//!   PROFILE_MAX_BYTES, texts cleaned and cut again on the way in.
//! - What this version does not know is kept: a line with another key goes back as it was, a block, a mark or a layout it
//!   has no drawing for stays in its place. A file of a newer version is read for what is known of it and never written
//!   over, and one that does not read is set aside before another is written at its name.
//!
//! Nothing here is logged but counts and sizes: a profile is all names.

use crate::prelude::*;

/// The profile's folder in the data root.
pub const PROFILE_DIR: &str = "profile";
/// All of the folder's files together, and the text in it. What would pass it is not read and not written.
pub const PROFILE_MAX_BYTES: usize = 1 << 20;
pub const PROFILE_INI_MAX: usize = 64 << 10;
const LOCAL_MAX: usize = 4 << 10;
/// What drawing all the page's ink together may cost (page.rs page_cost): a quarter of what one page of a notebook may,
/// for this one is drawn while its reader waits.
pub const PROFILE_COST_MAX: f64 = PAGE_COST_MAX / 4.0;
/// The version of profile.ini and local.ini, their first line.
const VERSION: u32 = 1;

/// The longest name, typed line and title, in characters (not in bytes: a kana counts as one, as a letter does).
pub const PROFILE_NAME_MAX: usize = 24;
pub const PROFILE_LINE_MAX: usize = 60;
pub const PROFILE_TITLE_MAX: usize = 60;
/// How many works, covers and stickers a page has room for.
pub const PROFILE_WORKS: usize = 3;
pub const PROFILE_COVERS: usize = 4;
pub const PROFILE_STICKERS: usize = 8;
/// How many lines of a kind that repeats are read: more is no page of ours.
const LINES_MAX: usize = 64;

/// A text that was typed, or read from a file, made fit for the page: what draws as nothing or turns text left out as
/// in a sticker's name (`sticker_name_shown`), a control character a space, no space at either end, and at most `max`
/// characters.
pub fn profile_text(s: &str, max: usize) -> String {
    let s: String = sticker_name_shown(s).chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    s.trim().chars().take(max).collect::<String>().trim_end().to_string()
}

/// A month of a year: the closest the page says when something was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Month {
    pub y: i32,
    pub m: u8,
}
impl Month {
    pub(crate) fn parse(s: &str) -> Option<Month> {
        civil_parse_month(s).map(|(y, m)| Month { y, m })
    }
    pub(crate) fn text(self) -> String {
        civil_month_text(self.y, self.m)
    }
}

/// The ledger's numbers as they were last counted, so that the page has them the moment it opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numbers {
    pub strokes: u64,
    /// pages with ink on them
    pub pages: u64,
    pub notebooks: u64,
    /// the favorite tool, by ToolKind's number (docs/FORMAT.md, Registry); None with no ink
    pub pen: Option<i32>,
    /// pages by what their ink is for, in INK_KINDS' order
    pub kinds: [u32; INK_KINDS.len()],
}

/// A mark that was earned, by its id, and when. One that was already true when this device first counted has no month:
/// nobody knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Earned {
    pub id: String,
    pub month: Option<Month>,
    /// what a later version wrote after these
    rest: String,
}
impl Earned {
    pub fn new(id: &str, month: Option<Month>) -> Earned {
        Earned { id: id.to_string(), month, rest: String::new() }
    }
}

/// A block of the page, by its word (profileview.rs BLOCKS has the ones this version draws), and after it the choices made
/// for it, as they are written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockLine {
    pub word: String,
    pub choices: String,
}

/// A corner of a box, the one a sticker's place is counted from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}
pub const CORNERS: [(&str, Corner); 4] =
    [("tl", Corner::TopLeft), ("tr", Corner::TopRight), ("bl", Corner::BottomLeft), ("br", Corner::BottomRight)];

/// Where a sticker lies: its middle, `dx` and `dy` hundredths of a row from a corner of a block or of the sheet, so that it
/// goes with what it was put beside in every layout and every theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StickerPlace {
    /// which file: sticker-1 to sticker-8
    pub n: usize,
    /// a block's word, or SHEET
    pub at: String,
    pub corner: Corner,
    pub dx: i32,
    pub dy: i32,
    /// its size in percent of the ink's own
    pub scale: i32,
    /// what a later version wrote after these
    rest: String,
}
/// The sheet itself, in place of a block's word.
pub const SHEET: &str = "sheet";
impl StickerPlace {
    pub fn new(n: usize, at: &str, corner: Corner, dx: i32, dy: i32, scale: i32) -> StickerPlace {
        StickerPlace { n, at: at.to_string(), corner, dx, dy, scale, rest: String::new() }
    }
}

/// What profile.ini says. A word that this version does not know (a theme's, a layout's, a block's) is kept as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// the typed line
    pub line: String,
    /// the page's own theme and font, by their ids in settings.ini; empty while the owner has not chosen one for the
    /// page, which then looks as the device does
    pub theme: String,
    pub font: String,
    /// empty: the first of each (profileview.rs LAYOUTS, PAPERS)
    pub layout: String,
    pub paper: String,
    /// the blocks in order, the masthead not among them: it is always there. None while they were never chosen
    pub blocks: Option<Vec<BlockLine>>,
    /// the blocks that were taken off, for the choices made for each: it has them again when it is put back
    pub off: Vec<BlockLine>,
    /// the ledger's numbers left out, by their ids
    pub hide: Vec<String>,
    /// the marks earned, in the order they came
    pub stamps: Vec<Earned>,
    /// the oldest month a notebook was made in, ever seen
    pub since: Option<Month>,
    pub numbers: Option<Numbers>,
    /// the title under each work, and on each cover; empty: none there
    pub works: [String; PROFILE_WORKS],
    pub covers: [String; PROFILE_COVERS],
    pub stickers: Vec<StickerPlace>,
    /// the ledger's lines and the marks chosen for the card (profilecard.rs), by their ids; None while none were chosen, and
    /// empty where none is to be on it
    pub card_facts: Option<Vec<String>>,
    pub card_stamps: Option<Vec<String>>,
    /// the lines with a key this version does not know, or with an id that none of its own is written like
    pub(crate) other: Vec<String>,
    pub(crate) keep: Keep,
}

/// What writing profile.ini has to mind of the file that is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Keep {
    /// nothing: this version's, or none
    #[default]
    No,
    /// it does not read: set it aside first
    Aside,
    /// a newer version's: leave it
    Newer,
}

/// Why nothing was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileErr {
    /// the file there is a newer version's
    Newer,
    /// the folder would hold more than PROFILE_MAX_BYTES, or the text more than is read again
    TooLarge,
    /// the storage refused
    Write,
}

pub fn profile_dir() -> String {
    format!("{}/{}", store_root(), PROFILE_DIR)
}
fn file(name: &str) -> String {
    format!("{}/{}", profile_dir(), name)
}
const INI: &str = "profile.ini";
const LOCAL: &str = "local.ini";

// ---- the two texts ----

/// The version a text of ours is of, and its lines after the one that says it. None: it is none.
fn lines(b: &[u8]) -> Option<(u32, impl Iterator<Item = &str>)> {
    let t = std::str::from_utf8(b).ok()?;
    let mut lines = t.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).filter(|l| !l.is_empty());
    let v = lines.next()?.strip_prefix("v=")?.parse().ok().filter(|v| *v >= 1)?;
    Some((v, lines))
}

/// A word as the texts have them: a few letters, digits and dashes.
pub(crate) fn word(s: &str) -> Option<String> {
    let ok = !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    ok.then(|| s.to_string())
}

/// Several of them on one line, with spaces between; one this version does not know stays among them.
fn words(v: &str) -> Vec<String> {
    v.split(' ').filter(|w| !w.is_empty()).take(LINES_MAX).map(str::to_string).collect()
}

/// The place `n` of a key that ends in one ("work-2"), counted from 0, of `max`.
fn place(key: &str, stem: &str, max: usize) -> Option<usize> {
    let n: usize = key.strip_prefix(stem)?.strip_prefix('-')?.parse().ok()?;
    (1..=max).contains(&n).then(|| n - 1)
}

fn sticker_line(n: usize, v: &str) -> Option<StickerPlace> {
    let mut w = v.splitn(6, ' ');
    let at = word(w.next()?)?;
    let corner = w.next().and_then(|c| CORNERS.iter().find(|(id, _)| *id == c))?.1;
    // (a hundred rows either way is far off any sheet)
    let mut num = |lo: i32, hi: i32| w.next()?.parse::<i32>().ok().filter(|v| (lo..=hi).contains(v));
    let (dx, dy, scale) = (num(-10_000, 10_000)?, num(-10_000, 10_000)?, num(5, 400)?);
    Some(StickerPlace { n, at, corner, dx, dy, scale, rest: w.next().unwrap_or("").to_string() })
}

/// profile.ini read. None: these bytes are no profile.
fn parse(b: &[u8]) -> Option<Profile> {
    let (v, lines) = lines(b)?;
    let mut p = Profile { keep: if v > VERSION { Keep::Newer } else { Keep::No }, ..Profile::default() };
    let mut numbers = (Numbers::default(), false);
    for l in lines {
        let (key, v) = l.split_once('=').unwrap_or((l, ""));
        // (a value that is an id, or begins with one. One written as none of ours is a later version's: the line is kept)
        let (first, rest) = if matches!(key, "block" | "off" | "stamp") { v.split_once(' ').unwrap_or((v, "")) } else { (v, "") };
        let (id, rest) = (word(first), rest.trim());
        if id.is_none() && !v.trim().is_empty() && ["theme", "font", "layout", "paper", "block", "off", "stamp"].contains(&key) {
            p.other.push(l.to_string());
        }
        match key {
            "name" => p.name = profile_text(v, PROFILE_NAME_MAX),
            "line" => p.line = profile_text(v, PROFILE_LINE_MAX),
            "theme" => p.theme = id.unwrap_or(p.theme),
            "font" => p.font = id.unwrap_or(p.font),
            "layout" => p.layout = id.unwrap_or(p.layout),
            "paper" => p.paper = id.unwrap_or(p.paper),
            // (an empty one is a page with its masthead alone)
            "block" => {
                let blocks = p.blocks.get_or_insert_default();
                if let Some(word) = id.filter(|w| blocks.len() < LINES_MAX && blocks.iter().all(|b| b.word != *w)) {
                    blocks.push(BlockLine { word, choices: rest.to_string() });
                }
            }
            "off" => {
                if let Some(word) = id.filter(|w| p.off.len() < LINES_MAX && p.off.iter().all(|b| b.word != *w)) {
                    p.off.push(BlockLine { word, choices: rest.to_string() });
                }
            }
            "hide" => p.hide = words(v),
            // (an empty one: none of them is on the card)
            "card-facts" => p.card_facts = Some(words(v)),
            "card-stamps" => p.card_stamps = Some(words(v)),
            "stamp" => {
                let (first, after) = rest.split_once(' ').unwrap_or((rest, ""));
                let month = Month::parse(first);
                if let Some(id) = id.filter(|id| p.stamps.len() < LINES_MAX && p.stamps.iter().all(|s| s.id != *id)) {
                    p.stamps.push(Earned { id, month, rest: if month.is_some() { after } else { rest }.to_string() });
                }
            }
            "since" => p.since = Month::parse(v),
            "strokes" => numbers = (Numbers { strokes: v.parse().unwrap_or(0), ..numbers.0 }, true),
            "pages" => numbers.0.pages = v.parse().unwrap_or(0),
            "notebooks" => numbers.0.notebooks = v.parse().unwrap_or(0),
            "pen" => numbers.0.pen = v.parse().ok().filter(|n| (0..256).contains(n)),
            "kinds" => numbers.0.kinds.iter_mut().zip(v.split(' ')).for_each(|(k, v)| *k = v.parse().unwrap_or(0)),
            _ => {
                if let Some(i) = place(key, "work", PROFILE_WORKS) {
                    p.works[i] = profile_text(v, PROFILE_TITLE_MAX);
                } else if let Some(i) = place(key, "cover", PROFILE_COVERS) {
                    p.covers[i] = profile_text(v, PROFILE_TITLE_MAX);
                } else if let Some(s) = place(key, "sticker", PROFILE_STICKERS).and_then(|i| sticker_line(i + 1, v)) {
                    p.stickers.retain(|o| o.n != s.n);
                    p.stickers.push(s);
                } else {
                    p.other.push(l.to_string());
                }
            }
        }
    }
    p.numbers = numbers.1.then_some(numbers.0);
    Some(p)
}

/// profile.ini as p is written: what is empty has no line, and what this version does not know comes last, as it was.
pub(crate) fn text(p: &Profile) -> String {
    let mut out = format!("v={VERSION}\n");
    let mut line = |key: &str, v: &str| {
        if !v.is_empty() {
            out.push_str(&format!("{key}={v}\n"));
        }
    };
    line("name", &profile_text(&p.name, PROFILE_NAME_MAX));
    line("line", &profile_text(&p.line, PROFILE_LINE_MAX));
    for (key, v) in [("theme", &p.theme), ("font", &p.font), ("layout", &p.layout), ("paper", &p.paper)] {
        line(key, v);
    }
    for b in p.blocks.iter().flatten() {
        line("block", format!("{} {}", b.word, b.choices).trim_end());
    }
    if p.blocks.as_ref().is_some_and(Vec::is_empty) {
        line("block", " ");
    }
    for b in &p.off {
        line("off", format!("{} {}", b.word, b.choices).trim_end());
    }
    line("hide", &p.hide.join(" "));
    for (key, chosen) in [("card-facts", &p.card_facts), ("card-stamps", &p.card_stamps)] {
        if let Some(chosen) = chosen {
            line(key, if chosen.is_empty() { " ".to_string() } else { chosen.join(" ") }.as_str());
        }
    }
    for (stem, titles) in [("work", &p.works[..]), ("cover", &p.covers[..])] {
        for (i, t) in titles.iter().enumerate() {
            line(&format!("{stem}-{}", i + 1), &profile_text(t, PROFILE_TITLE_MAX));
        }
    }
    for s in &p.stickers {
        let corner = CORNERS.iter().find(|(_, c)| *c == s.corner).map_or("tl", |(id, _)| id);
        line(&format!("sticker-{}", s.n), format!("{} {corner} {} {} {} {}", s.at, s.dx, s.dy, s.scale, s.rest).trim_end());
    }
    for s in &p.stamps {
        let words = [s.id.clone(), s.month.map(Month::text).unwrap_or_default(), s.rest.clone()];
        line("stamp", &words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    }
    line("since", &p.since.map(Month::text).unwrap_or_default());
    if let Some(n) = &p.numbers {
        line("strokes", &n.strokes.to_string());
        line("pages", &n.pages.to_string());
        line("notebooks", &n.notebooks.to_string());
        line("pen", &n.pen.map(|k| k.to_string()).unwrap_or_default());
        line("kinds", &n.kinds.map(|k| k.to_string()).join(" "));
    }
    for l in &p.other {
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// A text of ours in the folder: what is there, and whether something is there that does not read.
fn read_text(name: &str, cap: usize) -> (Option<Vec<u8>>, bool) {
    let b = read_file_max(&file(name), cap);
    // (a link, a folder or a file past its cap is an entry that does not read)
    let there = b.is_some() || std::fs::symlink_metadata(file(name)).is_ok();
    (b, there)
}

thread_local!(static NAME: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) });
/// The name on the page, for a row that shows it each time it is drawn: the file is read once, and the name is then the one
/// last read or written.
pub fn profile_name() -> String {
    if let Some(name) = NAME.with(|n| n.borrow().clone()) {
        return name;
    }
    profile_load().name
}

/// The profile as it is kept. With none there, or one that does not read, a first one: empty, to be filled. Looking
/// changes nothing on the storage.
pub fn profile_load() -> Profile {
    let p = load();
    NAME.with(|n| *n.borrow_mut() = Some(p.name.clone()));
    p
}
fn load() -> Profile {
    let (b, there) = read_text(INI, PROFILE_INI_MAX);
    match b.as_deref().and_then(parse) {
        Some(p) => {
            if p.keep == Keep::Newer {
                qlog!("profile: a newer version's (%d bytes): read for what is known, never written", b.map_or(0, |b| b.len()) as i32);
            }
            p
        }
        None => {
            if there {
                qlog!("profile: it does not read; set aside when another is written");
            }
            Profile { keep: if there { Keep::Aside } else { Keep::No }, ..Profile::default() }
        }
    }
}

/// Whether a file of the folder is one of the profile's, by its name. Another one, put there by hand or left by a write that
/// was cut short, is none of its business: it takes none of its room.
fn ours(name: &str) -> bool {
    let stem = name.strip_suffix(".txt").or_else(|| name.strip_suffix(".qpg"));
    name == INI || name == LOCAL || stem.is_some_and(|s| ["picture", "line", "note"].contains(&s) || place(s, "work", PROFILE_WORKS).or(place(s, "sticker", PROFILE_STICKERS)).is_some())
}

/// How many bytes the profile's files have together, but for the ones named.
fn others(names: &[String]) -> u64 {
    std::fs::read_dir(profile_dir())
        .into_iter()
        .flat_map(|dir| dir.flatten())
        .filter(|e| e.file_name().to_str().is_some_and(|n| ours(n) && names.iter().all(|o| o != n)))
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| m.len()))
        .sum()
}
/// Whether this part's file of `bytes` leaves the folder no larger than it may be, once the one there has gone.
pub(crate) fn part_fits(part: Part, bytes: usize) -> bool {
    bytes <= part_room(part)
}
/// How many bytes this part's file may have beside the others.
pub(crate) fn part_room(part: Part) -> usize {
    (PROFILE_MAX_BYTES as u64).saturating_sub(others(&part_names(part))) as usize
}

/// Whether `bytes` at `name` leave the folder no larger than a profile may be.
fn fits(name: &str, bytes: usize) -> Result<(), ProfileErr> {
    if others(&[name.to_string()]) + bytes as u64 > PROFILE_MAX_BYTES as u64 {
        qlog!("profile: %d bytes more than it may hold: not written", bytes as i32);
        return Err(ProfileErr::TooLarge);
    }
    Ok(())
}

/// `data` at `name` in the folder, atomically, the folder made if it is not there. (`fits` was asked.)
fn write(name: &str, data: &[u8]) -> Result<(), ProfileErr> {
    if mkdir_p(&profile_dir()) != 0 || write_file_atomic(&file(name), data) != 0 {
        qlog!("profile: could not be written");
        return Err(ProfileErr::Write);
    }
    Ok(())
}

/// One of the two texts written, at most the `cap` it is read back with: never over a newer version's, and what does not
/// read is set aside first; the file is this version's from then on. What is refused leaves everything as it was.
fn write_text(name: &str, cap: usize, keep: &mut Keep, t: &str) -> Result<(), ProfileErr> {
    if *keep == Keep::Newer {
        return Err(ProfileErr::Newer);
    }
    if t.len() > cap {
        qlog!("profile: a text of %d bytes is longer than it is read: not written", t.len() as i32);
        return Err(ProfileErr::TooLarge);
    }
    fits(name, t.len())?;
    if *keep == Keep::Aside {
        set_aside(name)?;
    }
    *keep = Keep::No;
    write(name, t.as_bytes())
}

/// Moves what is at `name` out of the way, where it is kept and never read.
fn set_aside(name: &str) -> Result<(), ProfileErr> {
    let aside = format!("{}.damaged-{}", file(name), wall_time());
    match std::fs::rename(file(name), aside) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(ProfileErr::Write),
        _ => {
            qlog!("profile: one that did not read is set aside");
            Ok(())
        }
    }
}

/// Whether the profile may be written at all: not one of a newer version.
pub fn profile_writable(p: &Profile) -> bool {
    p.keep != Keep::Newer
}

/// Whether profile.ini is one to write in without being asked: not a newer version's, nor one that does not read, which
/// somebody may still want to mend; that one gives way when its owner sets the page up again.
pub fn profile_own(p: &Profile) -> bool {
    p.keep == Keep::No
}

/// Writes profile.ini (`write_text`).
pub fn profile_save(p: &mut Profile) -> Result<(), ProfileErr> {
    let t = text(p);
    write_text(INI, PROFILE_INI_MAX, &mut p.keep, &t)?;
    NAME.with(|n| *n.borrow_mut() = Some(p.name.clone()));
    Ok(())
}

// ---- what stays on this device ----

/// local.ini: which notebook each cover stands for, by its folder's name; empty where none. It is never read by anybody
/// but this device, and goes nowhere.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileLocal {
    pub covers: [String; PROFILE_COVERS],
    pub(crate) other: Vec<String>,
    pub(crate) keep: Keep,
}

pub fn profile_local_load() -> ProfileLocal {
    let (b, there) = read_text(LOCAL, LOCAL_MAX);
    let Some((v, lines)) = b.as_deref().and_then(lines) else {
        return ProfileLocal { keep: if there { Keep::Aside } else { Keep::No }, ..ProfileLocal::default() };
    };
    let mut l = ProfileLocal { keep: if v > VERSION { Keep::Newer } else { Keep::No }, ..ProfileLocal::default() };
    for t in lines {
        let (key, v) = t.split_once('=').unwrap_or((t, ""));
        match place(key, "cover", PROFILE_COVERS) {
            Some(i) => l.covers[i] = v.to_string(),
            None => l.other.push(t.to_string()),
        }
    }
    l
}

pub fn profile_local_save(l: &mut ProfileLocal) -> Result<(), ProfileErr> {
    let mut out = format!("v={VERSION}\n");
    for (i, id) in l.covers.iter().enumerate().filter(|(_, id)| !id.is_empty()) {
        out.push_str(&format!("cover-{}={id}\n", i + 1));
    }
    for t in &l.other {
        out.push_str(t);
        out.push('\n');
    }
    write_text(LOCAL, LOCAL_MAX, &mut l.keep, &out)
}

/// The titles on the shelf as they are now: a notebook this device has lends its cover its name of today, and one that is
/// gone leaves its place empty. A cover that stands for none here (a profile brought from another device) has the title
/// it was kept with.
pub fn profile_covers(p: &Profile, local: &ProfileLocal, nbs: &[NotebookInfo]) -> [String; PROFILE_COVERS] {
    std::array::from_fn(|i| match local.covers[i].as_str() {
        "" => p.covers[i].clone(),
        id => nbs.iter().find(|n| n.id.as_str() == id).map(|n| profile_text(n.name.as_str(), PROFILE_TITLE_MAX)).unwrap_or_default(),
    })
}

// ---- the pictures and the ink ----

/// A picture the page keeps: a piece of pixels, or a drawing.
#[derive(Clone, Debug)]
pub enum Art {
    Pixels(PixGrid),
    Ink(Group),
}

/// The parts beside profile.ini. One that is not there, does not read or would pass the profile's size, or its budget of
/// drawing, is None: the page draws without it.
#[derive(Clone, Debug, Default)]
pub struct ProfileParts {
    /// the ones whose file is there and cannot be shown, and why
    pub unread: Vec<(Part, StickerErr)>,
    pub picture: Option<Art>,
    /// the line written by hand
    pub line: Option<Group>,
    pub note: Option<Group>,
    pub works: [Option<Art>; PROFILE_WORKS],
    pub stickers: [Option<Group>; PROFILE_STICKERS],
}

/// The strokes of g at another place and size, their widths with them.
pub fn group_at(g: &Group, spot: Spot) -> Vec<Box<Stroke>> {
    let mut g = g.clone();
    lasso_scale_widths(&mut g, spot.scale);
    lasso_placed_strokes(&g, spot, 300.0)
}

/// How far a line that is kept may be from the one that was written, in its own px, and by how much (degrees) its pen's tilt.
const THIN_PX: f32 = 0.25;
const THIN_TILT: f32 = 2.0;
/// The most points in a row that are left out, and the longest without one (ms): under the 250 that a pen whose ink pools
/// where it stands counts between two points at the most (brush.rs POOL_GAP_MOST_MS).
const THIN_RUN: usize = 64;
const THIN_MS: i64 = 200;

/// Ink for the page, without the points that say nothing: a pen's are a few hundred a second, and where the ones between two
/// others are on the way from one to the other, as hard and as tilted, the line is the same without them. Pixel art is cell by
/// cell, and the Spray is what the time makes it: they stay as they are.
pub fn ink_thinned(g: Group) -> Group {
    ink_thinned_by(g, 1.0)
}
/// The same with a line `k` times as far from the one that was written: for ink that has to be small, on a card.
pub(crate) fn ink_thinned_by(mut g: Group, k: f32) -> Group {
    for s in &mut g.strokes {
        let tool = stroke_render_tool(s);
        if s.pts.len() < 3 || tool == TOOL_SPRAY || brush_cells(tool, stroke_tip(s)) {
            continue;
        }
        // (so much of the pressure is half a px of the line's width)
        let hard = (0.5 / mm_to_px(s.params.size_max_mm, 300.0).max(1.0)).clamp(0.004, 0.03);
        s.pts = thinned(&s.pts, k, hard);
    }
    g
}
fn thinned(pts: &[PenSample], k: f32, hard: f32) -> Vec<PenSample> {
    let (mut kept, mut from) = (vec![pts[0]], 0);
    while from + 1 < pts.len() {
        let mut to = from + 1;
        while to + 1 < pts.len() && to - from < THIN_RUN && (pts[to + 1].t_ms as i64 - pts[from].t_ms as i64).abs() <= THIN_MS && on_the_way(&pts[from..=to + 1], k, hard) {
            to += 1;
        }
        kept.push(pts[to]);
        from = to;
    }
    kept
}
/// Whether the points between the first and the last of these are on the way from one to the other, one after another. (How
/// hard and how tilted the pen was shows more than where: three times as far off is the most, however large k is.)
fn on_the_way(pts: &[PenSample], k: f32, hard: f32) -> bool {
    let (px, hard, tilt) = (THIN_PX * k, hard * k.min(3.0), THIN_TILT * k.min(3.0));
    let (a, b) = (&pts[0], &pts[pts.len() - 1]);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let long = (dx * dx + dy * dy).sqrt();
    let mut last = 0.0;
    pts[1..pts.len() - 1].iter().all(|p| {
        let t = if long > 0.0 { (((p.x - a.x) * dx + (p.y - a.y) * dy) / (long * long)).clamp(0.0, 1.0) } else { 0.0 };
        let (ox, oy) = (p.x - lerpf(a.x, b.x, t), p.y - lerpf(a.y, b.y, t));
        let like = |a: f32, b: f32, p: f32, most: f32| (p - lerpf(a, b, t)).abs() <= most;
        let on = ox * ox + oy * oy <= px * px && (last - t) * long <= px;
        last = t.max(last);
        on && like(a.pressure, b.pressure, p.pressure, hard) && like(a.tilt_x, b.tilt_x, p.tilt_x, tilt) && like(a.tilt_y, b.tilt_y, p.tilt_y, tilt)
    })
}

/// What drawing this ink costs, as a page of its own.
pub(crate) fn ink_cost(g: &Group) -> f64 {
    page_cost_with(&page_new(g.w, g.h, PAPER_BLANK), &g.strokes, 300.0)
}

/// The parts, read in the page's order while they fit the profile's size together, and drawing them its budget.
pub fn profile_parts() -> ProfileParts {
    let mut left = PROFILE_MAX_BYTES;
    let mut read = |name: String| {
        let b = read_file_max(&file(&name), left)?;
        left -= b.len();
        Some(b)
    };
    let mut unread = Vec::new();
    // (a sticker's file, and held to all that one is, its size, its strokes, its work to draw; then to what is left)
    let mut budget = PROFILE_COST_MAX;
    let mut drawing = |part: Part, b: Option<Vec<u8>>| {
        let Some(b) = b else {
            if part_names(part).iter().any(|name| std::fs::symlink_metadata(file(name)).is_ok()) {
                unread.push((part, StickerErr::NotRead));
            }
            return None;
        };
        let no = match sticker_parse(&b).map(|g| (ink_cost(&g), g)) {
            Ok((cost, g)) if cost <= budget => {
                budget -= cost;
                return Some(g);
            }
            r => r.err().unwrap_or(StickerErr::TooLarge),
        };
        qlog!("profile: a drawing left out: %s", sticker_err_name(no));
        unread.push((part, no));
        None
    };
    let mut ink = |part: Part| drawing(part, read(format!("{}.qpg", part.stem())));
    let (line, note) = (ink(Part::Line), ink(Part::Note));
    let stickers = std::array::from_fn(|i| ink(Part::Sticker(i)));
    let mut art = |part: Part| {
        // (the pixels first: a picture is written in one form, and the other goes after it)
        let pixels = read(format!("{}.txt", part.stem())).and_then(|b| pixel_draft_parse(&b)).map(Art::Pixels);
        pixels.or_else(|| drawing(part, read(format!("{}.qpg", part.stem()))).map(Art::Ink))
    };
    let (picture, works) = (art(Part::Picture), std::array::from_fn(|i| art(Part::Work(i))));
    ProfileParts { unread, picture, line, note, works, stickers }
}

// ---- what is left in a box ----

fn draft_name(part: Part) -> String {
    format!("{}-draft.qpg", part.stem())
}
/// The ink that was left in the box for this part before it was used; None where there is none, or none that reads.
pub fn profile_draft(part: Part) -> Option<Group> {
    sticker_parse(&read_file_max(&file(&draft_name(part)), STICKER_MAX_BYTES)?).ok()
}
/// Keeps it, or with None takes it away. (It is no part of the page, and takes none of its room.)
pub fn profile_draft_save(part: Part, ink: Option<&Group>) {
    let kept = match ink.map(sticker_bytes) {
        None => {
            _ = std::fs::remove_file(file(&draft_name(part)));
            return;
        }
        Some(Ok(b)) => write(&draft_name(part), &b).is_ok(),
        Some(Err(_)) => false,
    };
    if !kept {
        qlog!("profile: what is in the box could not be kept");
    }
}

/// The owner's picture alone, for the button that opens the page.
pub fn profile_picture() -> Option<Art> {
    let read = |form: &str| read_file_max(&file(&format!("picture.{form}")), PROFILE_MAX_BYTES);
    let pixels = read("txt").and_then(|b| pixel_draft_parse(&b)).map(Art::Pixels);
    pixels.or_else(|| sticker_parse(&read("qpg")?).ok().filter(|g| ink_cost(g) <= PROFILE_COST_MAX).map(Art::Ink))
}

/// Which part of the page a picture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Picture,
    Line,
    Note,
    /// counted from 0
    Work(usize),
    Sticker(usize),
}
impl Part {
    fn stem(self) -> String {
        match self {
            Part::Picture => "picture".into(),
            Part::Line => "line".into(),
            Part::Note => "note".into(),
            Part::Work(i) => format!("work-{}", i + 1),
            Part::Sticker(i) => format!("sticker-{}", i + 1),
        }
    }
}

/// A part's file as it is kept: which of the two forms, and its bytes; None where there is none. (Bytes, not what they
/// say: one this version does not read goes back as it was too.)
pub(crate) type PartFile = Option<(usize, Vec<u8>)>;
fn part_names(part: Part) -> [String; 2] {
    ["txt", "qpg"].map(|form| format!("{}.{form}", part.stem()))
}
pub(crate) fn part_file(part: Part) -> PartFile {
    part_names(part).iter().enumerate().find_map(|(k, name)| Some((k, read_file_max(&file(name), PROFILE_MAX_BYTES)?)))
}
/// `art` as its file is written.
pub(crate) fn part_bytes(art: Option<&Art>) -> Result<PartFile, ProfileErr> {
    Ok(match art {
        Some(Art::Pixels(g)) => Some((0, pixel_draft_bytes(g))),
        Some(Art::Ink(g)) => Some((1, sticker_bytes(g).map_err(|_| ProfileErr::TooLarge)?)),
        None => None,
    })
}

/// Keeps a copy of `art` as this part of the page, in place of the one there, or with None takes it away.
pub fn profile_part_save(part: Part, art: Option<&Art>) -> Result<(), ProfileErr> {
    part_put(part, &part_bytes(art)?)
}
pub(crate) fn part_put(part: Part, kept: &PartFile) -> Result<(), ProfileErr> {
    if part == Part::Picture {
        crate::profileview::profile_face_forget();
    }
    let names = part_names(part);
    if let Some((k, data)) = kept {
        // (the other form of it goes)
        if !part_fits(part, data.len()) {
            qlog!("profile: a part of %d bytes is more than it may hold: not written", data.len() as i32);
            return Err(ProfileErr::TooLarge);
        }
        write(&names[*k], data)?;
    }
    for (_, name) in names.iter().enumerate().filter(|(i, _)| kept.as_ref().is_none_or(|(k, _)| k != i)) {
        match std::fs::remove_file(file(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(ProfileErr::Write),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A data root of its own, the profile's folder not made yet.
    pub(crate) fn root(name: &str) -> String {
        let base = std::env::var("GRIMOIRE_TEST_TMP").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let r = base.join(format!("profile-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(&r).unwrap();
        assert_eq!(store_init(r.to_str().unwrap()), 0);
        r.to_str().unwrap().to_string()
    }
    fn put(name: &str, b: &[u8]) {
        std::fs::create_dir_all(profile_dir()).unwrap();
        std::fs::write(file(name), b).unwrap();
    }
    fn get(name: &str) -> String {
        String::from_utf8(std::fs::read(file(name)).unwrap()).unwrap()
    }
    fn names() -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(profile_dir()).map(|d| d.flatten().map(|e| e.file_name().into_string().unwrap()).collect()).unwrap_or_default();
        v.sort();
        v
    }

    fn sample() -> Profile {
        Profile {
            name: "Wren Halloway".into(),
            line: "Notes, maps and small machines.".into(),
            theme: "retro".into(),
            font: "cozette".into(),
            layout: "board".into(),
            paper: "dots".into(),
            blocks: Some(vec![
                BlockLine { word: "ledger".into(), choices: String::new() },
                BlockLine { word: "stamps".into(), choices: "first-notebook pages-100".into() },
            ]),
            hide: vec!["strokes".into(), "since".into()],
            stamps: vec![
                Earned::new("first-notebook", Some(Month { y: 2025, m: 3 })),
                Earned::new("pages-100", None),
            ],
            since: Some(Month { y: 2025, m: 3 }),
            numbers: Some(Numbers { strokes: 128_400, pages: 1212, notebooks: 37, pen: Some(6), kinds: [739, 267, 0, 109, 97] }),
            works: ["Moth study".into(), String::new(), "The garden, mapped".into()],
            covers: ["Field notes".into(), "Sketchbook".into(), String::new(), String::new()],
            stickers: vec![StickerPlace::new(1, SHEET, Corner::TopRight, -120, 80, 100), StickerPlace::new(4, "ledger", Corner::BottomLeft, 0, -30, 75)],
            ..Profile::default()
        }
    }

    /// A file of ink with a stroke of a tool this version does not have.
    pub(crate) fn newer_ink() -> Vec<u8> {
        let mut b = sticker_bytes(&drawing(20)).unwrap();
        // (the first stroke's tool, after the header's 20 bytes)
        b[20] = 200;
        assert_eq!(sticker_parse(&b).err(), Some(StickerErr::NewerPen));
        b
    }

    /// A part whose file is there and does not show is known, with why; one that is not there is not.
    #[test]
    fn a_part_that_cannot_be_shown_is_known() {
        let r = root("unread");
        put("note.qpg", &newer_ink());
        put("work-2.qpg", b"rubbish");
        put("picture.txt", b"rubbish");
        put("work-1.txt", &pixel_draft_bytes(&PixGrid::new(16, 16)));
        put("sticker-4.qpg", &sticker_bytes(&drawing(20)).unwrap());
        let p = profile_parts();
        let mut no = p.unread.clone();
        no.sort_by_key(|(part, _)| part.stem());
        assert_eq!(no, [(Part::Note, StickerErr::NewerPen), (Part::Picture, StickerErr::NotRead), (Part::Work(1), StickerErr::NotRead)]);
        assert!(p.note.is_none() && p.works[0].is_some() && p.stickers[3].is_some());
        std::fs::remove_dir_all(r).unwrap();
    }

    /// What is left in a box waits in a file of its own beside the part, which takes none of the page's room.
    #[test]
    fn what_is_left_in_a_box_is_no_part_of_the_page() {
        let r = root("box");
        assert!(profile_draft(Part::Note).is_none());
        profile_draft_save(Part::Note, None);
        assert!(names().is_empty());
        profile_draft_save(Part::Note, Some(&drawing(20)));
        assert_eq!((names(), profile_draft(Part::Note).map(|g| g.strokes.len())), (vec!["note-draft.qpg".to_string()], Some(1)));
        assert!(profile_draft(Part::Line).is_none() && profile_parts().note.is_none() && profile_parts().unread.is_empty());
        assert_eq!(part_room(Part::Line), PROFILE_MAX_BYTES);
        profile_draft_save(Part::Note, None);
        assert!(names().is_empty() && profile_draft(Part::Note).is_none());
        std::fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn a_profile_reads_back_as_it_was_written() {
        for p in [Profile::default(), sample(), Profile { blocks: Some(Vec::new()), ..Profile::default() }, Profile { numbers: Some(Numbers::default()), ..sample() }, Profile { card_facts: Some(Vec::new()), card_stamps: Some(vec!["drawings".into()]), ..sample() }] {
            let t = text(&p);
            assert_eq!(parse(t.as_bytes()).as_ref(), Some(&p), "{t}");
            assert_eq!(parse(t.replace('\n', "\r\n").as_bytes()), Some(p));
        }
        assert_eq!(text(&Profile::default()), "v=1\n");
        let t = text(&sample());
        for l in ["name=Wren Halloway", "block=stamps first-notebook pages-100", "stamp=pages-100", "stamp=first-notebook 2025-03", "kinds=739 267 0 109 97", "sticker-1=sheet tr -120 80 100"] {
            assert!(t.lines().any(|x| x == l), "{l}: {t}");
        }
    }

    // What this version does not know goes back as it came: a line with a key of its own, a word where one is expected, an id
    // written as none of ours is, and what follows what is known.
    #[test]
    fn what_is_not_known_is_kept() {
        let t = "v=1\nname=Ash\ntheme=neon\nlayout=spiral\nblock=guestbook marks 5\nblock=ledger\nstamp=walked-home 2027-01\nsticker-2=guestbook tl 5 5 100 turn 90\nguild=crest.qpg\nplain words\n\
            hide=strokes Later_one\nfont=Terminess\nblock=guest_book marks\nstamp=first_words 2026-01\nstamp=pages-100 2026-09 gold\nstamp=drawings gold\n";
        let p = parse(t.as_bytes()).unwrap();
        assert_eq!((p.theme.as_str(), p.layout.as_str(), p.font.as_str()), ("neon", "spiral", ""));
        assert_eq!(p.stamps.iter().map(|s| (s.id.as_str(), s.month.is_some())).collect::<Vec<_>>(), [("walked-home", true), ("pages-100", true), ("drawings", false)]);
        assert_eq!(p.blocks.as_ref().unwrap().iter().map(|b| b.word.as_str()).collect::<Vec<_>>(), ["guestbook", "ledger"]);
        let again = text(&p);
        for l in t.lines() {
            assert!(again.lines().any(|x| x == l), "{l}: {again}");
        }
        assert_eq!(parse(again.as_bytes()), Some(p));
    }

    // What is chosen for the card: not chosen, nothing chosen and some chosen are three things, and a word a later version chose
    // is kept among them.
    #[test]
    fn what_is_chosen_for_the_card_is_kept() {
        let of = |t: &str| {
            let p = parse(format!("v=1\n{t}").as_bytes()).unwrap();
            assert_eq!(parse(text(&p).as_bytes()).as_ref(), Some(&p), "{t}");
            (p.card_facts, p.card_stamps, p.other.len())
        };
        let words = |w: &[&str]| Some(w.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        assert_eq!(of("name=Ana\n"), (None, None, 0));
        assert_eq!(of("card-facts=tool since\ncard-stamps= \n"), (words(&["tool", "since"]), words(&[]), 0));
        assert_eq!(of("card-facts=\ncard-stamps=drawings walked-home  Later_one\n"), (words(&[]), words(&["drawings", "walked-home", "Later_one"]), 0));
        assert_eq!(of(&format!("card-facts={}\n", "x ".repeat(400))).0.map(|w| w.len()), Some(LINES_MAX));
    }

    // A hostile or broken file: no panic, nothing out of range, no line that stands for more than one thing.
    #[test]
    fn a_strangers_file_is_held_to_the_rules() {
        assert_eq!([&b""[..], b"name=x\n", b"v=0\n", b"v=\n", b"v=x\nname=y\n", b"\xff\xfe", b"v=-1\n"].map(parse), [const { None }; 7]);
        let many = format!("v=1\n{}{}", "block=a\n".repeat(400), (0..400).map(|k| format!("block=b{k}\nstamp=s{k}\n")).collect::<String>());
        let p = parse(many.as_bytes()).unwrap();
        assert_eq!((p.blocks.unwrap().len(), p.stamps.len()), (LINES_MAX, LINES_MAX));
        let p = parse(
            b"v=1\ntheme=../../x\nblock=LEDGER\nblock=ledger\nblock=ledger again\nsince=2025-13\nstrokes=-4\npages=1e9\npen=99999\nkinds=1 x 3\nsticker-1=sheet xx 1 1 100\nsticker-9=sheet tl 1 1 100\nsticker-2=sheet tl 99999 1 100\nsticker-3=sheet tl 1 1 9000\nwork-0=a\nwork-4=b\n",
        )
        .unwrap();
        assert_eq!((p.theme.as_str(), p.since, p.stickers.len()), ("", None, 0));
        assert_eq!(p.blocks, Some(vec![BlockLine { word: "ledger".into(), choices: String::new() }]));
        assert_eq!(p.numbers, Some(Numbers { kinds: [1, 0, 3, 0, 0], ..Numbers::default() }));
        // (no title's place: kept as lines it does not know)
        assert!(p.works.iter().all(String::is_empty) && text(&p).contains("work-4=b\n"));
    }

    // Texts are counted in characters, and hold nothing that does not show or that turns what follows.
    #[test]
    fn a_text_is_cleaned_and_cut_in_characters() {
        assert_eq!(profile_text("  Ash\u{202e} Vale\u{200b}\t ", 24), "Ash Vale");
        assert_eq!(profile_text("one\u{2028}two\nthree", 24), "one two three");
        let kana = "\u{304b}".repeat(80);
        assert_eq!(profile_text(&kana, PROFILE_LINE_MAX).chars().count(), 60);
        // (cut before a space: none is left at the end)
        assert_eq!(profile_text("abc def", 4), "abc");
        assert_eq!(profile_text("\u{200f}\u{feff} ", 24), "");
        let p = parse(format!("v=1\nname={kana}\nline={kana}\nwork-1={kana}\n").as_bytes()).unwrap();
        assert_eq!([p.name, p.line, p.works[0].clone()].map(|s| s.chars().count()), [24, 60, 60]);
    }

    #[test]
    fn looking_writes_nothing_and_a_save_is_whole() {
        let r = root("save");
        assert_eq!(profile_load(), Profile::default());
        assert!(names().is_empty() && !std::path::Path::new(&profile_dir()).exists(), "a look made the folder");
        let mut p = sample();
        assert_eq!(profile_save(&mut p), Ok(()));
        assert_eq!((profile_load(), names()), (p.clone(), vec!["profile.ini".to_string()]));
        // a write that fails leaves the one before it
        FAIL_WRITE_AT.with(|c| c.set(1));
        let mut q = Profile { name: "Ash".into(), ..p.clone() };
        assert_eq!(profile_save(&mut q), Err(ProfileErr::Write));
        assert_eq!(profile_load(), p);
        std::fs::remove_dir_all(r).unwrap();
    }

    // A newer version's file is read for what is known and never written over, and one that does not read is kept aside.
    #[test]
    fn a_file_that_is_not_ours_to_write_is_never_lost() {
        let r = root("keep");
        let newer = "v=2\nname=Wren\nshape=round\n";
        put(INI, newer.as_bytes());
        let mut p = profile_load();
        assert_eq!(p.name, "Wren");
        assert_eq!(profile_save(&mut p), Err(ProfileErr::Newer));
        assert_eq!(get(INI), newer);

        for broken in [&b"\x00\x01rubbish"[..], b"", &vec![b'x'; PROFILE_INI_MAX + 1]] {
            let _ = std::fs::remove_dir_all(profile_dir());
            put(INI, broken);
            let mut p = profile_load();
            assert_eq!(p.name, "");
            assert_eq!(names(), ["profile.ini"], "a look moved it");
            p.name = "Wren".into();
            assert_eq!(profile_save(&mut p), Ok(()));
            assert_eq!(profile_load().name, "Wren");
            let aside = names().into_iter().find(|n| n.starts_with("profile.ini.damaged-")).unwrap();
            assert_eq!(std::fs::read(file(&aside)).unwrap(), broken);
            // and once only: the next save writes over its own
            assert_eq!((profile_save(&mut p), names().len()), (Ok(()), 2));
        }
        // a link is not followed, to read or to write
        let _ = std::fs::remove_dir_all(profile_dir());
        let out = format!("{r}/elsewhere");
        std::fs::write(&out, "v=1\nname=Other\n").unwrap();
        std::fs::create_dir_all(profile_dir()).unwrap();
        std::os::unix::fs::symlink(&out, file(INI)).unwrap();
        let mut p = profile_load();
        assert_eq!(p.name, "");
        assert_eq!(profile_save(&mut p), Ok(()));
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "v=1\nname=Other\n");
        std::fs::remove_dir_all(r).unwrap();
    }

    // What is written is read again: a text that would grow past what its reader takes stays as it was, one byte too many or
    // none to spare, and so does a broken one that nothing is written in the place of.
    #[test]
    fn a_text_is_never_written_longer_than_it_is_read() {
        let r = root("cap");
        let kept = |max: usize| format!("v=1\nname=Wren\nguild={}\n", "x".repeat(max - "v=1\nname=Wren\nguild=\n".len()));
        let full = kept(PROFILE_INI_MAX);
        put(INI, full.as_bytes());
        let mut p = profile_load();
        assert_eq!((profile_save(&mut p), p.name.as_str()), (Ok(()), "Wren"));
        p.stamps.push(Earned::new("pages-100", None));
        assert_eq!(profile_save(&mut p), Err(ProfileErr::TooLarge));
        assert_eq!((get(INI) == full, names().len(), profile_load().name.as_str()), (true, 1, "Wren"));
        put(INI, b"rubbish");
        p.keep = Keep::Aside;
        assert_eq!((profile_save(&mut p), get(INI).as_str(), names().len()), (Err(ProfileErr::TooLarge), "rubbish", 1));

        let full = kept(LOCAL_MAX);
        put(LOCAL, full.as_bytes());
        let mut l = profile_local_load();
        l.covers[0] = "20260101-000000-aaaa".into();
        assert_eq!((profile_local_save(&mut l), get(LOCAL) == full), (Err(ProfileErr::TooLarge), true));
        std::fs::remove_dir_all(r).unwrap();
    }

    // Another file in the folder, or what a write that was cut short left there, takes none of the profile's room; the
    // profile's own do, whatever is in them.
    #[test]
    fn what_is_not_the_profiles_does_not_stop_a_save() {
        let r = root("others");
        for other in ["photo.jpg", "note.qpg.tmp", "profile.ini.tmp", "work-4.qpg", "Note.qpg", "profile.ini.damaged-7"] {
            put(other, &vec![0; PROFILE_MAX_BYTES]);
        }
        let mut p = sample();
        assert_eq!(profile_save(&mut p), Ok(()));
        assert_eq!(profile_part_save(Part::Line, Some(&Art::Ink(drawing(200)))), Ok(()));
        put("sticker-8.qpg", &vec![0; PROFILE_MAX_BYTES]);
        assert_eq!(profile_save(&mut p), Err(ProfileErr::TooLarge));
        std::fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn the_shelf_knows_its_notebooks_on_this_device_alone() {
        let r = root("local");
        let mut l = ProfileLocal::default();
        l.covers = ["20260101-000000-aaaa".into(), "20260101-000000-bbbb".into(), String::new(), String::new()];
        assert_eq!(profile_local_save(&mut l), Ok(()));
        assert_eq!(profile_local_load(), l);
        let mut p = sample();
        p.covers[2] = "Maps".into();
        assert!(!text(&p).contains("20260101"));
        let nb = NotebookInfo { id: FixedStr::from_str("20260101-000000-aaaa"), name: FixedStr::from_str("Field notes, 2"), ..NotebookInfo::default() };
        // its name of today; gone; a title that stands for no notebook here; none
        assert_eq!(profile_covers(&p, &l, &[nb]), ["Field notes, 2", "", "Maps", ""].map(String::from));
        assert_eq!(profile_covers(&p, &ProfileLocal::default(), &[]), p.covers);
        std::fs::remove_dir_all(r).unwrap();
    }

    fn grid(v: u8, side: i32) -> PixGrid {
        let mut g = PixGrid::new(side, side);
        g.cells.fill(v);
        g
    }
    /// A drawing of `n` points.
    fn drawing(n: usize) -> Group {
        let mut p = ToolParams::default();
        tool_params_default(TOOL_BALLPOINT, &mut p);
        let mut s = stroke_new(TOOL_BALLPOINT, &p, 7);
        for i in 0..n {
            stroke_append(&mut s, &PenSample { x: 20.0 + (i % 350) as f32, y: 20.0 + (i % 250) as f32, pressure: 0.6, ..PenSample::default() }, 300.0);
        }
        let g = Group { w: 400, h: 300, strokes: vec![s], ..Group::default() };
        sticker_group(&g, 300.0).unwrap()
    }

    // The parts are copies in the folder, in one form each, and together no more than a profile may hold.
    #[test]
    fn the_parts_are_kept_in_one_form_and_within_the_size() {
        let r = root("parts");
        assert_eq!(profile_part_save(Part::Picture, Some(&Art::Pixels(grid(15, 32)))), Ok(()));
        assert_eq!(profile_part_save(Part::Line, Some(&Art::Ink(drawing(200)))), Ok(()));
        assert_eq!(profile_part_save(Part::Work(1), Some(&Art::Ink(drawing(90)))), Ok(()));
        assert_eq!(profile_part_save(Part::Sticker(7), Some(&Art::Ink(drawing(30)))), Ok(()));
        assert_eq!(names(), ["line.qpg", "picture.txt", "sticker-8.qpg", "work-2.qpg"]);
        let parts = profile_parts();
        assert!(matches!(&parts.picture, Some(Art::Pixels(g)) if *g == grid(15, 32)));
        assert_eq!(parts.line.as_ref().unwrap().strokes[0].pts.len(), 200);
        assert!(parts.note.is_none() && parts.works[0].is_none() && matches!(parts.works[1], Some(Art::Ink(_))) && parts.stickers[7].is_some());
        // the picture as a drawing: its pixels go
        assert_eq!(profile_part_save(Part::Picture, Some(&Art::Ink(drawing(40)))), Ok(()));
        assert!(names().contains(&"picture.qpg".to_string()) && !names().contains(&"picture.txt".to_string()));
        assert_eq!(profile_part_save(Part::Picture, None), Ok(()));
        assert!(profile_parts().picture.is_none());
        // 18 bytes a point: two of these are over a megabyte
        assert_eq!(profile_part_save(Part::Note, Some(&Art::Ink(drawing(40_000)))), Ok(()));
        assert_eq!(profile_part_save(Part::Work(0), Some(&Art::Ink(drawing(40_000)))), Err(ProfileErr::TooLarge));
        assert!(!names().iter().any(|n| n == "work-1.qpg"));
        // put there by hand: what does not fit any more is not read, and the rest is
        put("work-1.qpg", &sticker_bytes(&drawing(40_000)).unwrap());
        let parts = profile_parts();
        assert!(parts.note.is_some() && parts.line.is_some() && parts.works[0].is_none());
        put("sticker-1.qpg", b"no drawing");
        put("work-3.txt", b"no pixels");
        let parts = profile_parts();
        assert!(parts.stickers[0].is_none() && parts.works[2].is_none());
        std::fs::remove_dir_all(r).unwrap();
    }
    // The page is drawn while its reader waits: what would take too long together is left out, each part by itself, and a
    // light one after a heavy one is there.
    #[test]
    fn the_parts_share_one_budget_of_drawing() {
        let r = root("budget");
        // broad charcoal back and forth: a few KB
        let broad = |lines: i32| {
            let mut p = ToolParams::default();
            tool_params_default(TOOL_CHARCOAL, &mut p);
            (p.size_min_mm, p.size_max_mm) = (12.0, 12.0);
            let mut s = stroke_new(TOOL_CHARCOAL, &p, 3);
            for k in 0..lines {
                stroke_append(&mut s, &PenSample { x: if k % 2 == 0 { 100.0 } else { 1500.0 }, y: 100.0 + (k % 90) as f32 * 10.0, pressure: 1.0, ..PenSample::default() }, 300.0);
            }
            sticker_group(&Group { w: 1600, h: 1100, strokes: vec![s], ..Group::default() }, 300.0).unwrap()
        };
        let heavy = (4..).map(broad).find(|g| ink_cost(g) > PROFILE_COST_MAX * 0.35).unwrap();
        assert!(ink_cost(&heavy) < PROFILE_COST_MAX * 0.5 && ink_cost(&drawing(200)) < PROFILE_COST_MAX / 100.0);
        for part in [Part::Note, Part::Sticker(1), Part::Sticker(6), Part::Work(0)] {
            assert_eq!(profile_part_save(part, Some(&Art::Ink(heavy.clone()))), Ok(()));
        }
        assert_eq!(profile_part_save(Part::Work(2), Some(&Art::Ink(drawing(200)))), Ok(()));
        let p = profile_parts();
        assert_eq!((p.note.is_some(), p.stickers.map(|s| s.is_some())[1..].to_vec()), (true, vec![true, false, false, false, false, false, false]));
        assert_eq!(p.works.map(|w| w.is_some()), [false, false, true]);
        std::fs::remove_dir_all(r).unwrap();
    }
}
