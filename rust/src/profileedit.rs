//! profileedit.rs: what the owner of the profile page changes on it (issue #662), without a screen: each change a function of
//! the profile, and the steps that take them back.
//!
//! - A change is kept as it is made. `ProfileSteps::change` makes it, writes what is different and nothing else, and leaves
//!   everything as it was when that cannot be written. A profile of a newer version is changed by nothing here.
//! - A step holds what was arranged before it, and the files it replaced or took away, as bytes: a picture, a line by hand or a
//!   note taken off comes back with one. The name, the typed line, the shelf, the numbers and the marks are in none: an Undo of
//!   the page leaves them as they are now.
//! - What this version does not know is carried through all of it: a block it cannot draw keeps its place among the others, and
//!   its line; so do the words of `hide` and the ends of the lines of stickers.

use crate::prelude::*;
use crate::profilefile::*;
use crate::profilelayout::*;
use crate::profileview::*;
use std::collections::VecDeque;

/// How many changes can be taken back.
pub const PROFILE_STEPS: usize = 32;

// ---- keeping and taking back ----

/// What a step takes back.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Arranged {
    layout: String,
    paper: String,
    blocks: Option<Vec<BlockLine>>,
    off: Vec<BlockLine>,
    hide: Vec<String>,
    works: [String; PROFILE_WORKS],
    stickers: Vec<StickerPlace>,
}
impl Arranged {
    fn of(p: &Profile) -> Arranged {
        let p = p.clone();
        Arranged { layout: p.layout, paper: p.paper, blocks: p.blocks, off: p.off, hide: p.hide, works: p.works, stickers: p.stickers }
    }
    fn put(self, p: &mut Profile) {
        (p.layout, p.paper, p.blocks, p.off) = (self.layout, self.paper, self.blocks, self.off);
        (p.hide, p.works, p.stickers) = (self.hide, self.works, self.stickers);
    }
}

struct Step {
    was: Arranged,
    files: Vec<(Part, PartFile)>,
    /// it is not the files alone
    arranged: bool,
}

/// The changes made since the page was opened to be arranged, the last one at the end.
#[derive(Default)]
pub struct ProfileSteps {
    steps: VecDeque<Step>,
}
impl ProfileSteps {
    /// Changes p and keeps it, `parts` replaced (or, with None, taken away) with it. False: nothing was different, so nothing
    /// was written and there is nothing to take back. On an error p and its files are as they were.
    pub fn change(&mut self, p: &mut Profile, parts: &[(Part, Option<&Art>)], f: impl FnOnce(&mut Profile)) -> Result<bool, ProfileErr> {
        let was = Arranged::of(p);
        let Some(files) = keep(p, parts, f)? else { return Ok(false) };
        // (what no step holds is no step: a name typed, the line written. But the picture, the line or the note taken away is
        // one, for there is no sheet left to take it back on)
        let gone = |part: Part| parts.iter().any(|(q, art)| *q == part && art.is_none());
        let (files, written): (Vec<_>, Vec<_>) = files.into_iter().partition(|(part, _)| matches!(part, Part::Work(_) | Part::Sticker(_)) || gone(*part));
        for (part, _) in &written {
            self.forget(*part);
        }
        let arranged = was != Arranged::of(p);
        if arranged || !files.is_empty() {
            if self.steps.len() == PROFILE_STEPS {
                self.steps.pop_front();
            }
            self.steps.push_back(Step { was, files, arranged });
        }
        Ok(true)
    }
    /// A part was made anew on its own sheet: no step puts an older one over it.
    fn forget(&mut self, part: Part) {
        for s in &mut self.steps {
            s.files.retain(|(p, _)| *p != part);
        }
        self.steps.retain(|s| s.arranged || !s.files.is_empty());
    }

    pub fn can_undo(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Takes the last change back, and says which parts' files are other ones now. None: there is none. On an error the step
    /// is still there, but for one that would bring back more than the page has room for now, with its `parts` (TooLarge):
    /// that one is passed over, and the one before it is the next.
    pub fn undo(&mut self, p: &mut Profile, parts: &ProfileParts) -> Result<Option<Vec<Part>>, ProfileErr> {
        let Some(s) = self.steps.pop_back() else { return Ok(None) };
        let files: Vec<_> = s.files.iter().map(|(part, f)| (*part, f.clone())).collect();
        let done = if files.iter().all(|(part, f)| room_again(*part, f, parts)) { write(p, files, |p| s.was.clone().put(p)) } else { Err(ProfileErr::TooLarge) };
        match done {
            Ok(done) => Ok(Some(done.unwrap_or_default().into_iter().map(|(part, _)| part).collect())),
            Err(e) => {
                if e == ProfileErr::TooLarge { self.pass_over(p, &s.files) } else { self.steps.push_back(s) }
                Err(e)
            }
        }
    }
    /// These parts stay as they are now: so do a work's title and a sticker's place in the steps before, down to the one that
    /// has another file for the part.
    fn pass_over(&mut self, p: &Profile, files: &[(Part, PartFile)]) {
        for (part, _) in files {
            for s in self.steps.iter_mut().rev() {
                if s.files.iter().any(|(q, _)| q == part) {
                    break;
                }
                match *part {
                    Part::Work(i) => s.was.works[i] = p.works[i].clone(),
                    Part::Sticker(i) => {
                        s.was.stickers.retain(|t| t.n != i + 1);
                        s.was.stickers.extend(p.stickers.iter().find(|t| t.n == i + 1).cloned());
                    }
                    _ => {}
                }
            }
        }
    }
}
/// Whether there is room for a part's file once more, among the others and in what drawing them together may cost.
fn room_again(part: Part, f: &PartFile, parts: &ProfileParts) -> bool {
    let Some((_, b)) = f else { return true };
    part_fits(part, b.len()) && sticker_parse(b).map_or(true, |g| ink_cost(&g) + parts_cost(parts, part) <= PROFILE_COST_MAX)
}

fn keep(p: &mut Profile, parts: &[(Part, Option<&Art>)], f: impl FnOnce(&mut Profile)) -> Result<Option<Vec<(Part, PartFile)>>, ProfileErr> {
    if !profile_writable(p) {
        return Err(ProfileErr::Newer);
    }
    let files = parts.iter().map(|(part, art)| Ok((*part, part_bytes(*art)?))).collect::<Result<_, _>>()?;
    write(p, files, f)
}

/// Changes p, writes the files that are different, and returns what they were. None: nothing was.
fn write(p: &mut Profile, mut files: Vec<(Part, PartFile)>, f: impl FnOnce(&mut Profile)) -> Result<Option<Vec<(Part, PartFile)>>, ProfileErr> {
    if !profile_writable(p) {
        return Err(ProfileErr::Newer);
    }
    let was = p.clone();
    f(p);
    files.retain(|(part, f)| part_file(*part) != *f);
    let texts = text(p) != text(&was);
    if files.is_empty() && !texts {
        return Ok(None);
    }
    let old: Vec<_> = files.iter().map(|(part, _)| (*part, part_file(*part))).collect();
    let done = files.iter().try_for_each(|(part, f)| part_put(*part, f)).and_then(|()| if texts { profile_save(p) } else { Ok(()) });
    if let Err(e) = done {
        // (as well as the storage lets it: the ones that were not written are what they were)
        for (part, f) in &old {
            if part_file(*part) != *f && part_put(*part, f).is_err() {
                qlog!("profile: a part could not be put back");
            }
        }
        *p = was;
        return Err(e);
    }
    Ok(Some(old))
}

// ---- the blocks ----

/// The page's blocks as they are, also while nobody arranged them.
pub fn blocks_now(p: &Profile) -> Vec<BlockLine> {
    p.blocks.clone().unwrap_or_else(|| FIRST_BLOCKS.iter().map(|w| BlockLine { word: w.to_string(), choices: String::new() }).collect())
}

/// Puts a block in another's place in the page's order; the ones between move up or down by one.
pub fn block_move(p: &mut Profile, word: &str, to: &str) {
    let mut b = blocks_now(p);
    let at = |w: &str| b.iter().position(|b| b.word == w);
    if let (Some(from), Some(to)) = (at(word), at(to)) {
        if from != to {
            let line = b.remove(from);
            b.insert(to, line);
            p.blocks = Some(b);
        }
    }
}

/// Takes a block off the page. What it holds stays in its files, and the choices made for it in its line. (One this version does
/// not know is not on the page to be taken off, and could not be put back.)
pub fn block_take_off(p: &mut Profile, word: &str) {
    let mut b = blocks_now(p);
    if let Some(i) = b.iter().position(|b| b.word == word).filter(|_| known(word)) {
        let line = b.remove(i);
        p.off.retain(|o| o.word != line.word);
        if !line.choices.is_empty() {
            p.off.push(line);
        }
        p.blocks = Some(b);
    }
}

fn known(word: &str) -> bool {
    profile_blocks().any(|(w, _)| w == word)
}

/// Puts a block on the page, after the others, with the choices it had.
pub fn block_add(p: &mut Profile, word: &str) {
    let mut b = blocks_now(p);
    if b.iter().any(|b| b.word == word) || !known(word) {
        return;
    }
    let had = p.off.iter().position(|o| o.word == word).map(|i| p.off.remove(i));
    b.push(had.unwrap_or_else(|| BlockLine { word: word.to_string(), choices: String::new() }));
    p.blocks = Some(b);
}

/// Whether the page has room for one more block, this one, with all that are on it now.
pub fn block_has_room(v: &View, word: &str) -> bool {
    let mut p = v.profile.clone();
    block_add(&mut p, word);
    profile_left_off(&View { profile: &p, ..*v }).len() <= profile_left_off(v).len()
}

/// One of LAYOUTS. The one a page has without having chosen is no change.
pub fn set_layout(p: &mut Profile, id: &str) {
    if LAYOUTS.iter().any(|l| l.id == id) && (page_layout(&p.layout).id != id || !p.layout.is_empty() && p.layout != id) {
        p.layout = id.to_string();
    }
}
/// The paper a page has: one of PAPERS.
pub fn paper_now(p: &Profile) -> &'static str {
    PAPERS.into_iter().find(|id| *id == p.paper).unwrap_or(PAPERS[0])
}
pub fn set_paper(p: &mut Profile, id: &str) {
    if PAPERS.contains(&id) && (paper_now(p) != id || !p.paper.is_empty() && p.paper != id) {
        p.paper = id.to_string();
    }
}

/// Shows or leaves out a line of the ledger, by its id in LEDGER_LINES. The last one stays: false when it was asked to go.
pub fn ledger_show(p: &mut Profile, id: &str, show: bool) -> bool {
    let shown = |id: &&str| !p.hide.iter().any(|h| h == id);
    if !LEDGER_LINES.contains(&id) || shown(&id) == show {
        return true;
    }
    if !show && LEDGER_LINES.iter().filter(|l| shown(l)).count() <= 1 {
        return false;
    }
    if show {
        p.hide.retain(|h| h != id);
    } else {
        p.hide.push(id.to_string());
    }
    true
}

/// The page as it was before anybody arranged it: its first blocks in their order, its layout and its paper. A block taken off
/// by it keeps its choices, and one this version does not know stays on the page, after the others.
fn blocks_as_first(p: &mut Profile) {
    (p.layout, p.paper) = (String::new(), String::new());
    for b in blocks_now(p) {
        if !FIRST_BLOCKS.contains(&b.word.as_str()) {
            block_take_off(p, &b.word);
        }
    }
    for w in FIRST_BLOCKS {
        block_add(p, w);
    }
    let mut b = blocks_now(p);
    b.sort_by_key(|b| FIRST_BLOCKS.iter().position(|w| *w == b.word).unwrap_or(FIRST_BLOCKS.len()));
    let first = b.len() == FIRST_BLOCKS.len() && b.iter().all(|b| b.choices.is_empty());
    p.blocks = if first { None } else { Some(b) };
}
/// Start over: the blocks as above, and each sticker where a new one is put. `draw` draws a page, to say where there is room.
pub fn start_over(p: &mut Profile, parts: &ProfileParts, mut draw: impl FnMut(&Profile) -> PageDrawn) {
    blocks_as_first(p);
    if p.stickers.is_empty() {
        return;
    }
    let mut page = draw(&Profile { stickers: Vec::new(), ..p.clone() });
    for s in &mut p.stickers {
        // (one whose ink does not read keeps its line as it is, and so does one there is no place for)
        let Some(size) = parts.stickers.get(s.n - 1).and_then(|g| g.as_ref()).map(|g| sticker_size(g, s.scale)) else { continue };
        if let Some((x, y)) = sticker_home(&page, size) {
            sticker_put(s, &page, x, y);
            page.stickers.push((s.n, sticker_rect(size, x, y)));
        }
    }
}

// ---- the stickers ----

/// The sizes a sticker can have, in percent of STICKER_MIDDLE, or of its own size where it is smaller.
pub const STICKER_SIZES: [i32; 5] = [60, 80, 100, 135, 180];
/// The longest side of one of a middle size: the largest is then as large as a page has them.
const STICKER_MIDDLE: i32 = STICKER_SIDE * 100 / 180;

/// The sizes of this one, as its line in profile.ini has them, in percent of its ink's own.
pub fn sticker_scales(g: &Group) -> [i32; 5] {
    let long = g.w.max(g.h).max(1);
    let middle = long.min(STICKER_MIDDLE);
    // (at least what a sticker's line may say)
    STICKER_SIZES.map(|s| ((s * middle + long / 2) / long).max(5))
}
/// The size after this one, up or down; None at the end.
pub fn sticker_next_scale(g: &Group, scale: i32, larger: bool) -> Option<i32> {
    let s = sticker_scales(g);
    if larger { s.into_iter().find(|s| *s > scale) } else { s.into_iter().rev().find(|s| *s < scale) }
}

/// Why a sticker cannot lie where it was put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickerNo {
    /// on a word, a number, a mark or handwriting
    Words,
    /// on another sticker
    Sticker,
}

/// Whether sticker n of this size may lie with its middle at (x, y) of the page as it was drawn.
pub fn sticker_may_lie(page: &PageDrawn, n: usize, size: (i32, i32), x: i32, y: i32) -> Result<(), StickerNo> {
    let r = sticker_rect(size, x, y);
    if page.words.iter().any(|w| rect_overlaps(*w, r)) {
        return Err(StickerNo::Words);
    }
    if page.stickers.iter().any(|(o, at)| *o != n && rect_overlaps(*at, r)) {
        return Err(StickerNo::Sticker);
    }
    Ok(())
}

/// Puts a sticker's middle at (x, y) of the page as it was drawn: counted from the corner that is nearest, a block's or the
/// sheet's, in rows. `place` read back gives the same pixel.
pub fn sticker_put(s: &mut StickerPlace, page: &PageDrawn, x: i32, y: i32) {
    let sheet = (SHEET.to_string(), Rect::new(0, 0, PAGE_W, PAGE_H));
    let far = |(cx, cy): (i32, i32)| (x - cx).pow(2) + (y - cy).pow(2);
    let near = page.blocks.iter().chain([&sheet]).flat_map(|(at, r)| CORNERS.iter().map(move |(_, c)| (at, *c, corner_at(*r, *c)))).min_by_key(|(_, _, c)| far(*c));
    if let Some((at, corner, (cx, cy))) = near {
        // (away from nought, as it is read toward it)
        let rows = |d: i32| d.signum() * (d.abs() * 100 + ROW - 1).div_euclid(ROW);
        (s.at, s.corner, s.dx, s.dy) = (at.clone(), corner, rows(x - cx), rows(y - cy));
    }
}

/// Where a new sticker of this size is put: the free place nearest the middle of the page's outer edge, over no picture if
/// there is one. None: the page is full.
pub fn sticker_home(page: &PageDrawn, size: (i32, i32)) -> Option<(i32, i32)> {
    let (w, h) = size;
    let from = (PAGE_W - w / 2 - ROW / 4, PAGE_H / 2);
    let step = ROW / 4;
    let mut at: Vec<(i32, i32)> = (0..(PAGE_H - h) / step).flat_map(|y| (0..(PAGE_W - w) / step).map(move |x| (from.0 - x * step, h / 2 + y * step))).collect();
    at.sort_by_key(|(x, y)| (x - from.0).pow(2) + (y - from.1).pow(2));
    let free = |pictures: &[Rect]| {
        at.iter().copied().find(|(x, y)| {
            let r = sticker_rect(size, *x, *y);
            page.words.iter().chain(pictures).chain(page.stickers.iter().map(|(_, o)| o)).all(|o| !rect_overlaps(*o, r))
        })
    };
    free(&page.pictures).or_else(|| free(&[]))
}

/// A number for one more sticker: the first with no line, also not one this version cannot read, or, with none, that of one
/// that is not on the page as it was drawn, for its owner cannot take that off. None: eight are on the page.
pub fn sticker_free(p: &Profile, page: &PageDrawn) -> Option<usize> {
    let line = |n: usize| p.stickers.iter().any(|s| s.n == n) || p.other.iter().any(|l| l.starts_with(&format!("sticker-{n}=")));
    (1..=PROFILE_STICKERS).find(|n| !line(*n)).or_else(|| page.lost.first().copied())
}
/// Sticker n put on the page at its home, of a middle size, in place of one that had the number. Its ink is written with it
/// (Part::Sticker(n - 1)).
pub fn sticker_add(p: &mut Profile, page: &PageDrawn, n: usize, g: &Group) -> bool {
    let scale = sticker_scales(g)[2];
    let Some((x, y)) = sticker_home(page, sticker_size(g, scale)) else { return false };
    let mut s = StickerPlace::new(n, SHEET, Corner::TopLeft, 0, 0, scale);
    sticker_put(&mut s, page, x, y);
    sticker_take_off(p, n);
    p.stickers.push(s);
    true
}
pub fn sticker_take_off(p: &mut Profile, n: usize) {
    p.stickers.retain(|s| s.n != n);
}

// ---- a work to show ----

/// Why something cannot be on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtNo {
    /// there is no ink in it
    Empty,
    /// it does not read, or holds ink of a pen this version does not have
    NotRead,
    /// it is more than the file of one drawing may be
    File,
    /// drawing it alone is more work than the ink of a whole page may be (PROFILE_COST_MAX)
    Work,
    /// and so it is with what is on the page already
    PageWork,
    /// its file is more than the profile has room for beside its others (PROFILE_MAX_BYTES)
    PageFile,
}

/// The ink of a notebook's page as a work of its own: what shows of it on white, cut to its box, at the page's density. (The
/// page's paper, a document under it and its photo are no ink, and are not in it.)
pub fn work_of_page(p: &Page, dpi: f32) -> Result<Group, ArtNo> {
    if p.heavy {
        return Err(ArtNo::Work);
    }
    // (a hidden layer is left out where a page is drawn without it)
    let shown = page_stack(p).into_iter().filter(|l| !(l.hidden && layers_hide())).flat_map(|l| l.start..l.end.min(p.strokes.len()));
    let mut only = page_new(p.w, p.h, PAPER_BLANK);
    only.strokes = shown.map(|i| p.strokes[i].clone()).collect();
    let floors = page_floors(&only);
    let erasers = page_erasers(&only);
    let sees = |i: &usize| {
        let s = &only.strokes[*i];
        stroke_is_content(s) && stroke_visible_runs(&only, floors.as_deref(), s, *i, dpi, &erasers).is_none_or(|r| !r.is_empty())
    };
    let sel: Vec<usize> = (0..only.strokes.len()).filter(sees).collect();
    let g = sticker_group(&lasso_lift(&only, &sel, Vec::new(), dpi), dpi).ok_or(ArtNo::Empty)?;
    Ok(at_page_density(g, dpi))
}
/// A sticker of the library as a work.
pub fn work_of_sticker(file: &str, dpi: f32) -> Result<Group, ArtNo> {
    let no = |e| match e {
        StickerErr::Empty => ArtNo::Empty,
        StickerErr::TooLarge => ArtNo::Work,
        _ => ArtNo::NotRead,
    };
    sticker_read(file).map(|g| at_page_density(g, dpi)).map_err(no)
}
/// Ink as wide at 300 dpi, which the profile's page has, as it was at the density it was drawn at.
fn at_page_density(mut g: Group, dpi: f32) -> Group {
    if dpi != 300.0 {
        lasso_scale_widths(&mut g, dpi / 300.0);
        g.strokes = lasso_placed_strokes(&g, Spot { dx: 0.0, dy: 0.0, scale: 1.0 }, 300.0);
    }
    g
}

/// Whether `art` can be this part of the page, in place of what is there: asked before anything is written.
pub fn art_fits(part: Part, art: &Art, parts: &ProfileParts) -> Result<(), ArtNo> {
    let bytes = part_bytes(Some(art)).map_err(|_| ArtNo::File)?.map_or_else(Vec::new, |(_, b)| b);
    if let Art::Ink(g) = art {
        // (what would not be read again is not kept)
        sticker_parse(&bytes).map_err(|e| if e == StickerErr::TooLarge { ArtNo::Work } else { ArtNo::File })?;
        let cost = ink_cost(g);
        if cost > PROFILE_COST_MAX {
            return Err(ArtNo::Work);
        }
        if cost + parts_cost(parts, part) > PROFILE_COST_MAX {
            return Err(ArtNo::PageWork);
        }
    }
    if part_fits(part, bytes.len()) { Ok(()) } else { Err(ArtNo::PageFile) }
}
/// What drawing the page's ink costs without this part of it.
pub(crate) fn parts_cost(parts: &ProfileParts, but: Part) -> f64 {
    let ink = |a: &Option<Art>| match a {
        Some(Art::Ink(g)) => ink_cost(g),
        _ => 0.0,
    };
    let group = |g: &Option<Group>| g.as_ref().map_or(0.0, ink_cost);
    let one = [(Part::Picture, ink(&parts.picture)), (Part::Line, group(&parts.line)), (Part::Note, group(&parts.note))];
    let works = parts.works.iter().enumerate().map(|(i, a)| (Part::Work(i), ink(a)));
    let stickers = parts.stickers.iter().enumerate().map(|(i, g)| (Part::Sticker(i), group(g)));
    one.into_iter().chain(works).chain(stickers).filter(|(p, _)| *p != but).map(|(_, c)| c).sum()
}

/// The title a page's copy begins with: its notebook's name and its number, the name cut where both are too long.
pub fn work_title(notebook: &str, page: i32) -> String {
    let title = |name: &str| cformat!(tr("%s, page %d"), name, page);
    let left = PROFILE_TITLE_MAX.saturating_sub(title("").chars().count());
    profile_text(&title(&profile_text(notebook, left)), PROFILE_TITLE_MAX)
}
/// Whether this part's file is there and cannot be shown here.
pub fn part_unread(parts: &ProfileParts, part: Part) -> Option<StickerErr> {
    parts.unread.iter().find(|(p, _)| *p == part).map(|(_, e)| *e)
}
/// A place for one more work, of the PROFILE_WORKS there are: the first with neither a file nor a title, or else the first
/// with no file. One whose file cannot be shown is taken.
pub fn work_free(p: &Profile, parts: &ProfileParts) -> Option<usize> {
    let free = |i: &usize| parts.works[*i].is_none() && part_unread(parts, Part::Work(*i)).is_none();
    (0..PROFILE_WORKS).filter(free).min_by_key(|i| !p.works[*i].is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profilefile::tests::root;

    fn stroke(pts: &[(f32, f32)], tool: ToolKind) -> Box<Stroke> {
        let mut st = Settings::default();
        settings_default(&mut st);
        let mut s = stroke_new(tool, &st.tools[tool.0 as usize], 7 + pts.len() as u32);
        for (i, p) in pts.iter().enumerate() {
            let mut p = PenSample { x: p.0, y: p.1, pressure: 0.5, t_ms: i as u32 * 8, ..Default::default() };
            sample_as_stored(&mut p);
            stroke_append(&mut s, &p, 300.0);
        }
        s
    }
    fn wave(x: f32, y: f32, w: f32, n: usize) -> Box<Stroke> {
        stroke(&(0..n).map(|i| (x + w * i as f32 / n as f32, y + 20.0 * (i as f32 * 0.4).sin())).collect::<Vec<_>>(), TOOL_BALLPOINT)
    }
    fn sheet(w: i32, h: i32, strokes: Vec<Box<Stroke>>) -> Page {
        let mut p = page_new(w, h, PAPER_BLANK);
        p.strokes = strokes;
        *p
    }
    fn ink(w: f32) -> Group {
        work_of_page(&sheet(1860, 2480, vec![wave(300.0, 300.0, w, 40)]), 300.0).unwrap()
    }
    fn drawn(p: &Page) -> Canvas {
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, p.w, p.h), 0);
        page_render(&mut c, p, Rect::new(0, 0, p.w, p.h), 300.0);
        c
    }
    fn page_of(p: &Profile, parts: &ProfileParts) -> PageDrawn {
        assert_eq!(font_init(), 0);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, PAGE_W, PAGE_H), 0);
        profile_draw(&mut c, &View { profile: p, parts, covers: &p.covers, counting: false, books: Some(3), visitor: false, shown_w: PAGE_W })
    }
    fn files() -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<_> = std::fs::read_dir(profile_dir()).unwrap().flatten().map(|e| (e.file_name().into_string().unwrap(), std::fs::read(e.path()).unwrap())).collect();
        v.sort();
        v
    }
    /// What a page of a later version could have in it that this one does not know, and what it does.
    const LATER: &str = "v=1\nname=Wren Halloway\nline=Notes and maps.\nlayout=board\nblock=ledger wide\nblock=guestbook open 3\nblock=stamps\n\
        block=note plain\noff=featured large two\noff=apps x\nhide=strokes stars\nwork-1=Moth study\ncover-1=Field notes\n\
        sticker-1=sheet tr -300 400 100 turn=8\nstamp=first-notebook 2025-03 gold\nstamp=comet 2026-02\nsince=2025-03\nstrokes=900\npages=12\n\
        notebooks=3\nkinds=12 0 0 0 0\nsticker-9=sheet tl 1 1 100\nsticker-3=sheet middle 1 1 100\nshown-to=friends\nblock=Later_one x\n";

    struct Dice(u32);
    impl Dice {
        fn roll(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 16) as usize % n
        }
        fn one<T: Copy>(&mut self, of: &[T]) -> T {
            of[self.roll(of.len())]
        }
    }

    /// Any change at all, by dice. Returns whether it was one.
    fn change(d: &mut Dice, steps: &mut ProfileSteps, p: &mut Profile, parts: &ProfileParts) -> bool {
        const WORDS: [&str; 7] = ["ledger", "stamps", "featured", "shelf", "note", "guestbook", "nothing"];
        let (a, b) = (d.one(&WORDS), d.one(&WORDS));
        let g = ink(60.0 + d.roll(4) as f32 * 90.0);
        let art = Art::Ink(g.clone());
        let done = match d.roll(12) {
            0 | 1 => steps.change(p, &[], |p| block_move(p, a, b)),
            2 => steps.change(p, &[], |p| block_take_off(p, a)),
            3 => steps.change(p, &[], |p| block_add(p, a)),
            4 => steps.change(p, &[], |p| set_layout(p, d.one(&["two", "board", "column", "mosaic"]))),
            5 => steps.change(p, &[], |p| set_paper(p, d.one(&["blank", "dots", "ruled", "graph", "squares"]))),
            6 => steps.change(p, &[], |p| _ = ledger_show(p, d.one(&LEDGER_LINES), d.roll(2) == 0)),
            7 => steps.change(p, &[], |p| start_over(p, parts, |p| page_of(p, parts))),
            8 => match sticker_free(p, &PageDrawn::default()) {
                Some(n) => {
                    let page = page_of(p, parts);
                    steps.change(p, &[(Part::Sticker(n - 1), Some(&art))], |p| _ = sticker_add(p, &page, n, &g))
                }
                None => Ok(false),
            },
            9 => {
                let n = 1 + d.roll(PROFILE_STICKERS);
                let there = p.stickers.iter().any(|s| s.n == n);
                if there { steps.change(p, &[(Part::Sticker(n - 1), None)], |p| sticker_take_off(p, n)) } else { Ok(false) }
            }
            10 => {
                let (page, x, y) = (page_of(p, parts), d.roll(PAGE_W as usize) as i32, d.roll(PAGE_H as usize) as i32);
                let i = d.roll(p.stickers.len().max(1));
                steps.change(p, &[], |p| if let Some(s) = p.stickers.get_mut(i) { sticker_put(s, &page, x, y) })
            }
            _ => {
                let i = d.roll(PROFILE_WORKS);
                let on = d.roll(3) > 0;
                steps.change(p, &[(Part::Work(i), on.then_some(&art))], |p| p.works[i] = if on { work_title("Field notes", i as i32 + 1) } else { String::new() })
            }
        };
        done.unwrap()
    }

    /// Whatever is changed, in whatever order, and taken back again: the first profile, and its files to the byte. All along the
    /// lines this version does not know are there, and at least one line of the ledger.
    #[test]
    fn any_changes_taken_back_give_the_first_page() {
        root("edit-back");
        for (seed, first) in [(1, LATER), (2, LATER), (3, LATER), (4, "v=1\nname=Wren Halloway\n"), (5, "v=1\nblock= \n"), (6, "v=1\nlayout=column\npaper=mosaic\n")] {
            let _ = std::fs::remove_dir_all(profile_dir());
            std::fs::create_dir_all(profile_dir()).unwrap();
            std::fs::write(format!("{}/profile.ini", profile_dir()), first).unwrap();
            profile_part_save(Part::Work(0), Some(&Art::Ink(ink(80.0)))).unwrap();
            profile_part_save(Part::Sticker(0), Some(&Art::Ink(ink(120.0)))).unwrap();
            let mut p = profile_load();
            // (as this version writes it)
            profile_save(&mut p).unwrap();
            let (was, there) = (p.clone(), files());
            let kept = |t: String, line: &str| t.lines().any(|l| l == line);
            let unknown: Vec<&str> = first.lines().filter(|l| ["sticker-9", "sticker-3", "shown-to", "block=Later", "block=guest", "off=apps", "stamp=comet", "stamp=first"].iter().any(|k| l.starts_with(k))).collect();
            let mut d = Dice(seed);
            for _round in 0..4 {
                let (mut steps, mut n) = (ProfileSteps::default(), 0);
                for _ in 0..40 {
                    let parts = profile_parts();
                    let before = files();
                    let changed = change(&mut d, &mut steps, &mut p, &parts);
                    assert_eq!(changed, files() != before, "what is written is what was changed");
                    n += changed as usize;
                    // (the page on the storage is the page in the hand)
                    assert_eq!(profile_load(), p);
                    for l in &unknown {
                        assert!(kept(text(&p), l), "{l} is lost:\n{}", text(&p));
                    }
                    assert!(!first.contains("stars") || p.hide.iter().any(|h| h == "stars"));
                    assert!(LEDGER_LINES.iter().any(|l| p.hide.iter().all(|h| h != l)));
                    if n == PROFILE_STEPS {
                        break;
                    }
                }
                while steps.undo(&mut p, &profile_parts()).unwrap().is_some() {}
                assert_eq!((&p, files()), (&was, there.clone()));
            }
        }
    }

    /// Thirty-two can be taken back and no more; what is typed meanwhile, and what is counted, stays.
    #[test]
    fn an_undo_takes_back_what_was_arranged_and_nothing_else() {
        root("edit-steps");
        let (mut p, mut steps) = (profile_load(), ProfileSteps::default());
        for i in 0..40 {
            assert_eq!(steps.change(&mut p, &[], |p| set_paper(p, PAPERS[1 + i % 3])), Ok(true));
        }
        assert_eq!(steps.change(&mut p, &[], |p| set_paper(p, PAPERS[1])), Ok(false), "it has that one");
        // (a name is no step, and neither is a line)
        assert_eq!(steps.change(&mut p, &[], |p| p.name = "Wren Halloway".into()), Ok(true));
        assert_eq!(steps.change(&mut p, &[], |p| p.name = "Wren Halloway".into()), Ok(false));
        assert_eq!(steps.change(&mut p, &[], |p| p.line = "Notes and maps.".into()), Ok(true));
        p.numbers = Some(Numbers { strokes: 9, ..Numbers::default() });
        let mut n = 0;
        while steps.undo(&mut p, &profile_parts()).unwrap().is_some() {
            n += 1;
        }
        assert_eq!((n, p.paper.as_str(), p.name.as_str(), p.line.as_str()), (32, PAPERS[1 + 7 % 3], "Wren Halloway", "Notes and maps."));
        assert_eq!((steps.can_undo(), profile_load()), (false, p));
    }

    /// What was taken away with one tap comes back with one. What was made anew on its own sheet is not undone from the page,
    /// and no older step puts another over it.
    #[test]
    fn a_picture_taken_off_comes_back_and_a_new_one_stays() {
        root("edit-parts");
        let (mut p, mut steps) = (profile_load(), ProfileSteps::default());
        let (one, two) = (Art::Ink(ink(80.0)), Art::Ink(ink(160.0)));
        for part in [Part::Picture, Part::Line, Part::Note] {
            assert_eq!(steps.change(&mut p, &[(part, Some(&one))], |_| {}), Ok(true));
            assert!(!steps.can_undo(), "{part:?}: made on its own sheet");
            let kept = part_file(part);
            assert_eq!(steps.change(&mut p, &[(part, None)], |_| {}), Ok(true));
            assert_eq!((steps.undo(&mut p, &profile_parts()), part_file(part)), (Ok(Some(vec![part])), kept), "{part:?}");
            // taken off, then made again: the step that would bring the first back is gone, another one is not
            steps.change(&mut p, &[], |p| set_layout(p, "board")).unwrap();
            steps.change(&mut p, &[(part, None)], |_| {}).unwrap();
            steps.change(&mut p, &[(part, Some(&two))], |_| {}).unwrap();
            let made = part_file(part);
            assert_eq!((steps.undo(&mut p, &profile_parts()), part_file(part), page_layout(&p.layout).id), (Ok(Some(vec![])), made, "two"), "{part:?}");
            assert!(!steps.can_undo());
        }
    }

    #[test]
    fn a_newer_versions_page_is_never_written() {
        root("edit-newer");
        std::fs::create_dir_all(profile_dir()).unwrap();
        std::fs::write(format!("{}/profile.ini", profile_dir()), "v=2\nname=Wren Halloway\nblock=ledger\n").unwrap();
        let (mut p, there) = (profile_load(), files());
        let (was, mut steps, art) = (p.clone(), ProfileSteps::default(), Art::Ink(ink(80.0)));
        assert_eq!(steps.change(&mut p, &[], |p| block_take_off(p, "ledger")), Err(ProfileErr::Newer));
        assert_eq!(steps.change(&mut p, &[(Part::Picture, Some(&art))], |_| {}), Err(ProfileErr::Newer));
        assert_eq!(steps.change(&mut p, &[(Part::Note, Some(&art))], |p| p.name.clear()), Err(ProfileErr::Newer));
        assert_eq!((&p, files(), steps.can_undo()), (&was, there, false));
    }

    /// The storage refuses: the page is as it was, on it and in the hand, and the step that could not be taken back still can.
    #[test]
    fn what_cannot_be_kept_changes_nothing() {
        root("edit-refused");
        let (mut p, mut steps) = (profile_load(), ProfileSteps::default());
        let (one, two) = (Art::Ink(ink(80.0)), Art::Ink(ink(160.0)));
        steps.change(&mut p, &[(Part::Work(0), Some(&one))], |p| p.works[0] = "Moth study".into()).unwrap();
        steps.change(&mut p, &[(Part::Work(0), Some(&two))], |p| p.works[0] = "Harbor".into()).unwrap();
        let (was, there) = (p.clone(), files());
        // (a text longer than is read again: the work before it in the change is put back)
        let long = |p: &mut Profile| p.other.push("x".repeat(PROFILE_INI_MAX));
        assert_eq!(steps.change(&mut p, &[(Part::Work(0), None), (Part::Work(1), Some(&one))], long), Err(ProfileErr::TooLarge));
        assert_eq!((&p, files()), (&was, there.clone()));
        // (a folder where the text is to be written: this account may be one that no permission stops)
        let ini = format!("{}/profile.ini", profile_dir());
        std::fs::remove_file(&ini).unwrap();
        std::fs::create_dir_all(format!("{ini}/x")).unwrap();
        assert_eq!(steps.undo(&mut p, &profile_parts()), Err(ProfileErr::Write));
        assert_eq!((&p, part_file(Part::Work(0))), (&was, part_bytes(Some(&two)).unwrap()));
        std::fs::remove_dir_all(&ini).unwrap();
        assert_eq!(steps.undo(&mut p, &profile_parts()), Ok(Some(vec![Part::Work(0)])));
        assert_eq!((p.works[0].as_str(), part_file(Part::Work(0))), ("Moth study", part_bytes(Some(&one)).unwrap()));
        assert_eq!(steps.undo(&mut p, &profile_parts()), Ok(Some(vec![Part::Work(0)])));
        assert_eq!((p.works[0].as_str(), part_file(Part::Work(0))), ("", None));
    }

    fn words(p: &Profile) -> String {
        blocks_now(p).into_iter().map(|b| format!("{} {}", b.word, b.choices).trim_end().to_string()).collect::<Vec<_>>().join(", ")
    }

    #[test]
    fn a_block_takes_anothers_place() {
        let mut p = Profile::default();
        block_move(&mut p, "ledger", "ledger");
        block_move(&mut p, "note", "ledger");
        assert!(p.blocks.is_none(), "not there, or there already");
        block_move(&mut p, "ledger", "shelf");
        assert_eq!(words(&p), "stamps, shelf, ledger");
        block_move(&mut p, "ledger", "shelf");
        assert_eq!(words(&p), "stamps, ledger, shelf");
        block_move(&mut p, "shelf", "stamps");
        assert_eq!(words(&p), "shelf, stamps, ledger");
        // (nor is the masthead one of them)
        block_move(&mut p, "ledger", MASTHEAD);
        block_take_off(&mut p, MASTHEAD);
        block_add(&mut p, MASTHEAD);
        assert_eq!(words(&p), "shelf, stamps, ledger");
    }

    #[test]
    fn a_block_comes_back_as_it_was() {
        let line = |w: &str, c: &str| BlockLine { word: w.into(), choices: c.into() };
        let mut p = Profile { blocks: Some(vec![line("ledger", ""), line("stamps", "small"), line("guestbook", "open")]), ..Profile::default() };
        block_take_off(&mut p, "stamps");
        block_take_off(&mut p, "ledger");
        assert_eq!((words(&p).as_str(), &p.off), ("guestbook open", &vec![line("stamps", "small")]));
        for w in ["stamps", "stamps", "ledger", "guestbook", "nothing", "note"] {
            block_add(&mut p, w);
        }
        assert_eq!((words(&p).as_str(), p.off.len()), ("guestbook open, stamps small, ledger, note", 0));
        // start over: the first blocks; what a page did not begin with is off it, a block nobody here knows is not
        (p.layout, p.paper, p.name) = ("column".into(), "dots".into(), "Wren Halloway".into());
        start_over(&mut p, &ProfileParts::default(), |_| unreachable!("no sticker to place"));
        assert_eq!(words(&p), "ledger, stamps small, shelf, guestbook open");
        assert_eq!((p.layout.as_str(), p.paper.as_str(), p.name.as_str()), ("", "", "Wren Halloway"));
        let mut p = Profile::default();
        block_take_off(&mut p, "stamps");
        block_add(&mut p, "note");
        start_over(&mut p, &ProfileParts::default(), |_| unreachable!("no sticker to place"));
        assert_eq!(p, Profile::default());
    }

    /// The last line of the ledger stays, and its lines are the ones the page has.
    #[test]
    fn the_ledger_keeps_a_line() {
        let mut p = Profile { hide: vec!["stars".into()], ..Profile::default() };
        for l in &LEDGER_LINES[1..] {
            assert!(ledger_show(&mut p, l, false) && ledger_show(&mut p, l, false));
        }
        assert!(!ledger_show(&mut p, "tool", false) && ledger_show(&mut p, "stars", false));
        assert_eq!(p.hide.join(" "), "stars strokes pages notebooks mostly since");
        assert!(ledger_show(&mut p, "pages", true) && ledger_show(&mut p, "tool", false));
        assert_eq!(p.hide.join(" "), "stars strokes notebooks mostly since tool");
        // (by what the page says with one of them alone)
        let numbers = Some(Numbers { strokes: 9, pages: 4, notebooks: 1, pen: Some(TOOL_BALLPOINT.0), kinds: [4, 0, 0, 0, 0] });
        let mut lines = std::collections::BTreeSet::new();
        for l in LEDGER_LINES {
            let p = Profile { hide: LEDGER_LINES.iter().filter(|o| **o != l).map(|o| o.to_string()).collect(), numbers: numbers.clone(), since: Some(Month { y: 2025, m: 3 }), ..Profile::default() };
            let v = View { profile: &p, parts: &ProfileParts::default(), covers: &p.covers, counting: false, books: Some(1), visitor: false, shown_w: PAGE_W };
            let t = profile_ledger_text(&v);
            assert!(!t.is_empty() && !t.contains('|'), "{l}: {t}");
            lines.insert(t);
        }
        assert_eq!(lines.len(), LEDGER_LINES.len());
    }

    /// What a layout has no room for is known before it is taken, and is what the page then leaves off.
    #[test]
    fn a_page_says_what_it_has_room_for() {
        let all = ProfileParts { note: Some(ink(600.0)), works: [Some(Art::Ink(ink(400.0))), None, None], ..ProfileParts::default() };
        let covers: [String; PROFILE_COVERS] = std::array::from_fn(|i| format!("Notes {i}"));
        let mut d = Dice(11);
        for _ in 0..60 {
            let mut p = Profile { numbers: Some(Numbers { strokes: 9, pages: 4, notebooks: 1, pen: None, kinds: [4, 0, 0, 0, 0] }), covers: covers.clone(), ..Profile::default() };
            p.stamps = MARKS.iter().take(d.roll(10)).map(|m| Earned::new(m.id, None)).collect();
            p.layout = d.one(&LAYOUTS.each_ref().map(|l| l.id)).into();
            let all_words = ["ledger", "stamps", "featured", "shelf", "note"];
            p.blocks = Some(Vec::new());
            for _ in 0..d.roll(6) {
                block_add(&mut p, d.one(&all_words));
            }
            let base = p.clone();
            let shown = View { profile: &base, parts: &all, covers: &covers, counting: false, books: Some(1), visitor: false, shown_w: PAGE_W };
            let left = |p: &Profile| {
                let mut c = Canvas::default();
                canvas_init(&mut c, PAGE_W, PAGE_H);
                profile_draw(&mut c, &View { profile: p, ..shown }).left_off
            };
            assert_eq!(profile_left_off(&shown), left(&p));
            for w in all_words {
                let mut q = p.clone();
                block_add(&mut q, w);
                assert_eq!(block_has_room(&shown, w), left(&q).len() <= left(&p).len(), "{w} on {}", words(&p));
            }
            for l in &LAYOUTS {
                let mut q = p.clone();
                set_layout(&mut q, l.id);
                assert_eq!(profile_left_off(&View { profile: &q, ..shown }), left(&q));
            }
        }
    }

    /// A sticker put anywhere on the page is drawn there, to the pixel, in every layout; near a block it is counted from that
    /// block and goes with it; and where it may not lie is where the page would not draw it.
    #[test]
    fn a_sticker_lies_where_it_was_put() {
        let g = ink(200.0);
        let mut parts = ProfileParts { note: Some(ink(600.0)), ..ProfileParts::default() };
        parts.stickers[0] = Some(g.clone());
        parts.stickers[1] = Some(g.clone());
        let mut d = Dice(5);
        let (mut put, mut words, mut others) = (0, 0, 0);
        for l in &LAYOUTS {
            let mut p = Profile { name: "Wren Halloway".into(), layout: l.id.into(), ..Profile::default() };
            block_add(&mut p, "note");
            for n in [1, 2] {
                let page = page_of(&p, &parts);
                assert!(sticker_add(&mut p, &page, n, &g));
            }
            let page = page_of(&p, &parts);
            assert_eq!((page.stickers.len(), page.lost.len()), (2, 0));
            assert!(page.stickers.iter().all(|(_, s)| !page.pictures.iter().any(|o| rect_overlaps(*o, *s))), "{}: over no picture", l.id);
            let home = page.stickers[0].1;
            assert!(home.x + home.w > PAGE_W - ROW && (home.y + home.h / 2 - PAGE_H / 2).abs() < 14 * ROW, "{}: {home:?}", l.id);
            let size = sticker_size(&g, p.stickers[1].scale);
            for _ in 0..40 {
                let (x, y) = (d.roll(PAGE_W as usize) as i32, d.roll(PAGE_H as usize) as i32);
                let mut q = p.clone();
                sticker_put(&mut q.stickers[1], &page, x, y);
                let at = page_of(&q, &parts).stickers.iter().find(|s| s.0 == 2).map(|s| s.1);
                match sticker_may_lie(&page, 2, size, x, y) {
                    Ok(()) => {
                        assert_eq!(at, Some(sticker_rect(size, x, y)), "{} {x} {y}: {:?}", l.id, q.stickers[1]);
                        // (and kept: it is there when the page is read again)
                        let line = text(&q);
                        root("edit-lies");
                        profile_save(&mut q.clone()).unwrap();
                        assert_eq!((text(&profile_load()), profile_load().stickers.len()), (line, 2));
                        put += 1;
                    }
                    Err(no) => {
                        assert_ne!(at, Some(sticker_rect(size, x, y)));
                        if no == StickerNo::Words { words += 1 } else { others += 1 }
                    }
                }
            }
        }
        assert!(put > 10 && words > 10, "{put} {words} {others}");
        // beside a block: with it, wherever another layout has it
        let p = Profile::default();
        let page = page_of(&p, &parts);
        let shelf = page.blocks.iter().find(|b| b.0 == "shelf").unwrap().1;
        let mut s = StickerPlace::new(1, SHEET, Corner::TopLeft, 0, 0, 100);
        sticker_put(&mut s, &page, shelf.x + shelf.w - 30, shelf.y + shelf.h + 40);
        assert_eq!((s.at.as_str(), s.corner), ("shelf", Corner::BottomRight));
        sticker_put(&mut s, &page, PAGE_W - 20, PAGE_H - 30);
        assert_eq!((s.at.as_str(), s.corner, s.dx, s.dy), (SHEET, Corner::BottomRight, -36, -54));
    }

    /// Five sizes, each larger on the page than the one before, for ink of any size; the ends are ends.
    #[test]
    fn a_sticker_has_five_sizes() {
        for w in [20.0, 60.0, 150.0, 200.0, 700.0, 1500.0] {
            let g = ink(w);
            let sizes = sticker_scales(&g).map(|s| sticker_size(&g, s).0);
            assert!(sizes.windows(2).all(|s| s[0] < s[1]), "{w}: {sizes:?}");
            assert!(sizes[4] <= STICKER_SIDE + 20 && (w < 250.0 || sizes[4] > STICKER_SIDE - 16), "{w}: {sizes:?}");
            let (mut s, mut n) = (sticker_scales(&g)[0], 1);
            assert_eq!(sticker_next_scale(&g, s, false), None);
            while let Some(next) = sticker_next_scale(&g, s, true) {
                assert_eq!(sticker_next_scale(&g, next, false), Some(s));
                (s, n) = (next, n + 1);
            }
            assert_eq!(n, 5);
            // (one from another hand: the next of the five)
            assert_eq!(sticker_next_scale(&g, sticker_scales(&g)[2] + 1, true), Some(sticker_scales(&g)[3]));
        }
        // eight, and the numbers of lines that do not read are taken
        let mut p = Profile { other: vec!["sticker-2=sheet middle 1 1 100".into()], ..Profile::default() };
        let page = PageDrawn::default();
        for n in [1, 3, 4, 5, 6, 7, 8] {
            assert_eq!(sticker_free(&p, &PageDrawn::default()), Some(n));
            assert!(sticker_add(&mut p, &page, n, &ink(60.0)));
        }
        assert_eq!(sticker_free(&p, &PageDrawn::default()), None);
        sticker_take_off(&mut p, 5);
        assert_eq!(sticker_free(&p, &PageDrawn::default()), Some(5));
    }

    /// Start over puts the stickers where new ones go, each clear of the others, in the first page's arrangement.
    #[test]
    fn start_over_puts_the_stickers_at_the_edge() {
        let mut parts = ProfileParts::default();
        let mut p = Profile { layout: "column".into(), ..Profile::default() };
        for n in [1, 2, 3] {
            parts.stickers[n - 1] = Some(ink(150.0));
            p.stickers.push(StickerPlace::new(n, SHEET, Corner::TopLeft, 400 * n as i32, 3000, 80));
        }
        // (its ink does not read: its place is what it was)
        p.stickers.push(StickerPlace::new(4, "shelf", Corner::TopLeft, 1, 2, 100));
        start_over(&mut p, &parts, |p| page_of(p, &parts));
        let page = page_of(&p, &parts);
        assert_eq!((page.stickers.len(), &page.lost[..], p.layout.as_str()), (3, &[4][..], ""));
        assert!(page.stickers.iter().all(|s| s.1.x > PAGE_W / 2));
        assert_eq!((p.stickers[0].scale, &p.stickers[3]), (80, &StickerPlace::new(4, "shelf", Corner::TopLeft, 1, 2, 100)));
    }

    /// An Undo that would bring back what there is no room for any more is passed over, and says so once: the ones before it
    /// still work, and put no title and no sticker's place where another work and none now are.
    #[test]
    fn a_step_there_is_no_room_for_is_passed_over() {
        // (parts near the most there may be: one stroke dense enough that two of them do not fit)
        let big = |seed: f32| {
            let mut s = Vec::new();
            for y in 0..3 {
                s.push(stroke(&(0..11_000).map(|i| (100.0 + (i % 400) as f32 * 2.0, 100.0 + seed + y as f32 * 40.0 + (i % 7) as f32)).collect::<Vec<_>>(), TOOL_BALLPOINT));
            }
            Art::Ink(sticker_group(&lasso_lift(&sheet(1860, 2480, s), &[0, 1, 2], Vec::new(), 300.0), 300.0).unwrap())
        };
        root("edit-passed");
        let (one, two, small) = (big(0.0), big(9.0), Art::Ink(ink(90.0)));
        let len = |a: &Art| part_bytes(Some(a)).unwrap().unwrap().1.len();
        assert!(len(&one) + len(&two) > PROFILE_MAX_BYTES && len(&one) < PROFILE_MAX_BYTES);
        let (mut p, mut steps) = (Profile::default(), ProfileSteps::default());
        let page = page_of(&p, &ProfileParts::default());
        let Art::Ink(star) = &small else { unreachable!() };
        steps.change(&mut p, &[(Part::Sticker(0), Some(&one))], |p| _ = sticker_add(p, &page, 1, star)).unwrap();
        steps.change(&mut p, &[], |p| set_layout(p, "board")).unwrap();
        steps.change(&mut p, &[(Part::Sticker(0), None)], |p| sticker_take_off(p, 1)).unwrap();
        steps.change(&mut p, &[(Part::Work(0), Some(&two))], |p| p.works[0] = "Harbor".into()).unwrap();
        steps.change(&mut p, &[], |p| set_paper(p, "dots")).unwrap();
        steps.change(&mut p, &[(Part::Work(0), Some(&small))], |p| p.works[0] = "Moth study".into()).unwrap();
        steps.change(&mut p, &[(Part::Note, Some(&one))], |_| {}).unwrap();
        // the large work, with the note there now: not again
        assert_eq!(steps.undo(&mut p, &profile_parts()), Err(ProfileErr::TooLarge));
        assert_eq!((p.works[0].as_str(), paper_now(&p)), ("Moth study", "dots"));
        // the paper, and the title of the work there is with it
        assert_eq!(steps.undo(&mut p, &profile_parts()), Ok(Some(vec![])));
        assert_eq!((p.works[0].as_str(), paper_now(&p)), ("Moth study", "blank"));
        assert_eq!(steps.undo(&mut p, &profile_parts()), Ok(Some(vec![Part::Work(0)])));
        assert!(p.works[0].is_empty() && profile_parts().works[0].is_none());
        // the sticker: not again, and no step before has a place for one that has no ink
        assert_eq!(steps.undo(&mut p, &profile_parts()), Err(ProfileErr::TooLarge));
        assert_eq!(steps.undo(&mut p, &profile_parts()), Ok(Some(vec![])));
        assert_eq!((page_layout(&p.layout).id, p.stickers.len()), ("two", 0));
        assert_eq!((steps.undo(&mut p, &profile_parts()).is_ok(), steps.can_undo(), profile_load()), (true, false, p));
        // what drawing it costs is room too
        let mut full = ProfileParts { note: Some(ink(600.0)), ..ProfileParts::default() };
        let f = part_bytes(Some(&small)).unwrap();
        assert!(room_again(Part::Work(1), &f, &full));
        let g = full.note.as_mut().unwrap();
        let line = g.strokes[0].clone();
        while ink_cost(g) < PROFILE_COST_MAX * 0.9999 {
            g.strokes.extend(std::iter::repeat_n(line.clone(), 400));
        }
        assert!(!room_again(Part::Work(1), &f, &full) && room_again(Part::Note, &f, &full) && room_again(Part::Work(1), &None, &full));
    }

    /// With all eight taken, a new sticker has the place of one that is nowhere on the page, and Undo gives it back.
    #[test]
    fn a_sticker_that_is_nowhere_gives_its_place() {
        root("edit-lost");
        let (g, art) = (ink(60.0), Art::Ink(ink(60.0)));
        let (mut p, mut steps) = (Profile::default(), ProfileSteps::default());
        for n in 1..=PROFILE_STICKERS {
            let page = page_of(&p, &profile_parts());
            let at = sticker_free(&p, &page).unwrap();
            steps.change(&mut p, &[(Part::Sticker(at - 1), Some(&art))], |p| assert!(sticker_add(p, &page, at, &g))).unwrap();
            assert_eq!(at, n);
        }
        let page = page_of(&p, &profile_parts());
        assert_eq!((page.stickers.len(), sticker_free(&p, &page)), (8, None));
        // the third goes with a block that is taken off
        p.stickers[2] = StickerPlace::new(3, "note", Corner::TopLeft, 0, 0, 100);
        profile_save(&mut p).unwrap();
        let was = p.clone();
        let page = page_of(&p, &profile_parts());
        assert_eq!((&page.lost[..], sticker_free(&p, &page)), (&[3][..], Some(3)));
        assert!(steps.change(&mut p, &[(Part::Sticker(2), Some(&Art::Ink(ink(90.0))))], |p| _ = sticker_add(p, &page, 3, &g)).unwrap());
        let now = page_of(&p, &profile_parts());
        assert_eq!((now.stickers.len(), now.lost.len(), p.stickers.len()), (8, 0, 8));
        assert_eq!(steps.undo(&mut p, &profile_parts()), Ok(Some(vec![Part::Sticker(2)])));
        assert_eq!(p, was);
        // one of a newer version is on the page there: it is not given away
        std::fs::write(format!("{}/sticker-3.qpg", profile_dir()), crate::profilefile::tests::newer_ink()).unwrap();
        let page = page_of(&p, &profile_parts());
        assert_eq!((page.stickers.len(), sticker_free(&p, &page)), (7, None));
    }

    // ---- a work ----

    /// The work of a page is what its ink shows on white, without its paper and what was erased; and a hidden layer is in it or
    /// not as it is on the page drawn. (Pixel for pixel, but for a level of gray where a coordinate moved is rounded another way.)
    #[test]
    fn a_page_is_copied_as_its_ink_shows() {
        for hide in [false, true] {
            layers_hide_for_tests(hide);
            a_page_is_copied(hide);
        }
        layers_hide_for_tests(LAYERS_HIDE);
    }
    fn a_page_is_copied(hide: bool) {
        let mut p = sheet(1860, 2480, vec![wave(300.0, 400.0, 800.0, 60), wave(300.0, 700.0, 500.0, 60)]);
        p.paper = PAPER_GRID;
        // (a hole in the first; the second erased whole; ink over it)
        let rub = |pts: &[(f32, f32)]| stroke(pts, TOOL_ERASER);
        p.strokes.push(rub(&[(600.0, 380.0), (600.0, 400.0), (600.0, 420.0)]));
        for y in [660.0, 690.0, 720.0, 740.0] {
            p.strokes.push(rub(&(0..60).map(|i| (280.0 + i as f32 * 10.0, y)).collect::<Vec<_>>()));
        }
        p.strokes.push(wave(900.0, 420.0, 300.0, 30));
        // a layer over it, hidden, and another, shown
        p.strokes.push(layer_marker_new(3));
        p.strokes.push(wave(200.0, 1500.0, 900.0, 50));
        p.strokes.push(layer_marker_new(4));
        p.strokes.push(wave(500.0, 900.0, 400.0, 30));
        assert!(page_layer_set_hidden(&mut p, 3, true));
        let g = work_of_page(&p, 300.0).unwrap();
        assert!(g.links.is_empty() && g.src_nb.is_empty() && g.w < 1100 && (g.h < 600) == hide, "{} {}", g.w, g.h);
        p.paper = PAPER_BLANK;
        let c = drawn(&p);
        let ink = (0..c.px.len()).filter(|i| c.px[*i] < 255).fold(RECT_EMPTY, |r, i| rect_union(r, Rect::new(i as i32 % c.stride, i as i32 / c.stride, 1, 1)));
        let small = drawn(&sheet(g.w, g.h, g.strokes.clone()));
        let box_ = (0..small.px.len()).filter(|i| small.px[*i] < 255).fold(RECT_EMPTY, |r, i| rect_union(r, Rect::new(i as i32 % small.stride, i as i32 / small.stride, 1, 1)));
        assert_eq!((box_.w, box_.h), (ink.w, ink.h));
        for y in 0..ink.h {
            for x in 0..ink.w {
                let (a, b) = (c.px[((ink.y + y) * c.stride + ink.x + x) as usize], small.px[((box_.y + y) * small.stride + box_.x + x) as usize]);
                assert!(a.abs_diff(b) <= 2, "{a} is {b} at {x} {y}");
            }
        }
        // (and it is kept as it is)
        root("edit-work");
        profile_part_save(Part::Work(1), Some(&Art::Ink(g.clone()))).unwrap();
        let Some(Art::Ink(k)) = &profile_parts().works[1] else { panic!("not read") };
        assert_eq!(drawn(&sheet(k.w, k.h, k.strokes.clone())).px, small.px);
    }

    #[test]
    fn a_page_without_ink_has_no_work() {
        let none = |p: &Page| work_of_page(p, 300.0).err();
        let mut p = sheet(1860, 2480, Vec::new());
        p.paper = PAPER_GRID;
        assert_eq!(none(&p), Some(ArtNo::Empty));
        p.strokes = vec![wave(300.0, 400.0, 100.0, 20)];
        for y in [370.0, 385.0, 400.0, 415.0, 430.0] {
            p.strokes.push(stroke(&(0..30).map(|i| (280.0 + i as f32 * 5.0, y)).collect::<Vec<_>>(), TOOL_ERASER));
        }
        assert_eq!(none(&p), Some(ArtNo::Empty), "all of it erased");
        p.strokes = vec![layer_marker_new(1), wave(300.0, 400.0, 100.0, 20)];
        page_layer_set_hidden(&mut p, 1, true);
        layers_hide_for_tests(true);
        assert_eq!(none(&p), Some(ArtNo::Empty), "on a hidden layer");
        layers_hide_for_tests(LAYERS_HIDE);
        p.heavy = true;
        assert_eq!(none(&p), Some(ArtNo::Work), "a page that is not even shown");
        root("edit-no-sticker");
        assert_eq!(work_of_sticker("Moth.qpg", 300.0).err(), Some(ArtNo::NotRead));
        assert_eq!(work_of_sticker("../clipboard.qpg", 300.0).err(), Some(ArtNo::NotRead));
        let g = lasso_lift(&sheet(1860, 2480, vec![wave(300.0, 400.0, 100.0, 20)]), &[0], Vec::new(), 300.0);
        let name = sticker_save(&g, Some("Moth"), 300.0).unwrap();
        assert_eq!(work_of_sticker(&format!("{name}.qpg"), 300.0).map(|g| g.ink).ok(), Some(1));
    }

    /// Ink of a screen of another density is as wide on the page as on it, by its own pixels.
    #[test]
    fn a_work_keeps_its_lines() {
        let p = sheet(1404, 1872, vec![stroke(&[(100.0, 100.0), (300.0, 100.0), (500.0, 100.0)], TOOL_BALLPOINT)]);
        let g = work_of_page(&p, 227.0).unwrap();
        let k = g.strokes[0].params.size_max_mm / p.strokes[0].params.size_max_mm;
        assert!((k - 227.0 / 300.0).abs() < 1e-4 && (g.w - 400).abs() < 24, "{k} {}", g.w);
    }

    /// Each limit is told from the others, and nothing is written by asking.
    #[test]
    fn a_work_too_large_says_which_limit_it_is() {
        root("edit-limits");
        let page = |n: usize, pts: usize| Art::Ink(work_of_page(&sheet(1860, 2480, (0..n).map(|i| wave(100.0, 100.0 + (i % 200) as f32 * 11.0, 1600.0, pts)).collect()), 300.0).unwrap());
        let mut parts = ProfileParts::default();
        let ask = |parts: &ProfileParts, a: &Art| art_fits(Part::Work(0), a, parts);
        let fine = page(40, 60);
        assert_eq!(ask(&parts, &fine), Ok(()));
        assert_eq!(ask(&parts, &Art::Pixels(PixGrid::new(64, 64))), Ok(()));
        // its work to draw: alone, and with the rest
        let Art::Ink(g) = &fine else { unreachable!() };
        let one = ink_cost(g);
        let many = |k: f64| {
            let mut g = g.clone();
            let strokes = g.strokes.clone();
            while ink_cost(&g) < k {
                g.strokes.extend(strokes.iter().cloned());
                g.ink += strokes.len();
            }
            g
        };
        let heavy = many(PROFILE_COST_MAX * 1.02);
        assert_eq!(ask(&parts, &Art::Ink(heavy)), Err(ArtNo::Work));
        parts.note = Some(many(PROFILE_COST_MAX - 1.5 * one));
        assert_eq!(ask(&parts, &fine), Ok(()));
        parts.works[1] = Some(fine.clone());
        assert_eq!(ask(&parts, &fine), Err(ArtNo::PageWork));
        // (in place of what it replaces, not beside it)
        assert_eq!(art_fits(Part::Work(1), &fine, &parts), Ok(()));
        parts.works[1] = Some(Art::Pixels(PixGrid::new(16, 16)));
        assert_eq!(ask(&parts, &fine), Ok(()), "pixels are no ink");
        // the folder's room: a file near all of it, then none of a stranger's
        let parts = ProfileParts::default();
        std::fs::create_dir_all(profile_dir()).unwrap();
        std::fs::write(format!("{}/note.qpg", profile_dir()), vec![0u8; PROFILE_MAX_BYTES - 1000]).unwrap();
        assert_eq!(ask(&parts, &fine), Err(ArtNo::PageFile));
        assert_eq!(art_fits(Part::Note, &fine, &parts), Ok(()));
        std::fs::rename(format!("{}/note.qpg", profile_dir()), format!("{}/photo.bin", profile_dir())).unwrap();
        assert_eq!(ask(&parts, &fine), Ok(()));
        // the file of one drawing: more strokes than one may have
        let dots = Art::Ink(work_of_page(&sheet(1860, 2480, (0..20_100).map(|i| stroke(&[(50.0 + (i % 170) as f32 * 10.0, 50.0 + (i / 170) as f32 * 10.0)], TOOL_BALLPOINT)).collect()), 300.0).unwrap());
        assert_eq!(ask(&parts, &dots), Err(ArtNo::File));
        assert_eq!(files().len(), 1);
    }

    #[test]
    fn a_page_has_its_notebooks_name_for_a_title() {
        assert_eq!(work_title("Field notes", 12), "Field notes, page 12");
        let t = work_title(&"Observations ".repeat(8), 1204);
        assert!(t.chars().count() <= PROFILE_TITLE_MAX && t.ends_with(", page 1204"), "{t}");
        let mut parts = ProfileParts::default();
        assert_eq!(work_free(&Profile::default(), &parts), Some(0));
        parts.works = std::array::from_fn(|i| (i != 1).then(|| Art::Pixels(PixGrid::new(16, 16))));
        assert_eq!(work_free(&Profile::default(), &parts), Some(1));
        // (a place with a title waits for its picture, one with a file that is not shown has one)
        let titled = Profile { works: ["Moth study".into(), String::new(), String::new()], ..Profile::default() };
        let mut parts = ProfileParts::default();
        assert_eq!(work_free(&titled, &parts), Some(1));
        parts.unread = vec![(Part::Work(1), StickerErr::NewerPen)];
        assert_eq!((work_free(&titled, &parts), part_unread(&parts, Part::Work(1))), (Some(2), Some(StickerErr::NewerPen)));
        parts.works[2] = Some(Art::Pixels(PixGrid::new(16, 16)));
        assert_eq!(work_free(&titled, &parts), Some(0));
        parts.unread.push((Part::Work(0), StickerErr::NotRead));
        assert_eq!(work_free(&titled, &parts), None);
    }
}
