//! planner.rs: dated planners (#493): a notebook made of Custom layout pages (an index, a year, months, weeks, days
//! and notes) for a span of months, its tabs and day cells real document links, its pages named; planner.ini, the
//! page for today, and the links of pages whose layout changed.
//!
//! A plan is made first (planner_plan: the pages in order, their bindings and names, every link resolved to a page),
//! so the New planner sheet can say how many pages and links a span makes, and refuse one over the budgets, before
//! anything is written. planner_create then writes the plan as a notebook in a work folder (notebooks/.import-<id>,
//! as an import does) and renames it into place once whole: notebook.ini last, so a folder the boot cleaner finds
//! without it is removed and one with it is put in place. planner.ini (layouts/planner.ini) keeps the span and the
//! page map (`page.<pid>=<unit>:<date>`) that the page for today and a relink read.

use crate::prelude::*;
use std::collections::HashMap;

pub const PLANNER_MONTHS_MAX: u8 = 12;
pub const PLANNER_LINKS_MAX: usize = 14_000;
pub const PLANNER_PAGE_LINKS_MAX: usize = 1_000;
/// page kinds, append-only; their index is PlannerPage.kind and PlannerSpec.kinds'
pub const PLANNER_KINDS: [&str; 6] = ["index", "year", "month", "week", "day", "notes"];

#[derive(Clone, Debug, Default)]
pub struct PlannerSpec {
    pub start_y: i32,
    pub start_m: u8,
    pub months: u8,
    pub week_start: u8,
    /// a layout per kind; None: that kind is off
    pub kinds: [Option<LytDoc>; 6],
    pub notes_pages: u8,
    pub name_days: bool,
}
#[derive(Clone, Debug, Default)]
pub struct PlannerPage {
    pub kind: u8,
    pub date: Option<CivilDate>,
    pub layout: usize,
    pub vars: LytVars,
    pub name: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlannerLink {
    pub src: usize,
    pub dst: usize,
    pub rect: Rect,
}
#[derive(Clone, Debug, Default)]
pub struct PlannerPlan {
    pub layouts: Vec<LytDoc>,
    pub pages: Vec<PlannerPage>,
    pub links: Vec<PlannerLink>,
    pub notes_layout: Option<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlannerErr {
    NoPages,
    Pages(usize),
    Links(usize),
    PageLinks(usize),
    Layout(u8),
    Write,
}

// The kinds, by their index in PLANNER_KINDS.
const K_INDEX: usize = 0;
const K_YEAR: usize = 1;
const K_MONTH: usize = 2;
const K_WEEK: usize = 3;
const K_DAY: usize = 4;
const K_NOTES: usize = 5;

/// planner.ini: its first line's word, the major this build reads and writes, its name in the notebook's layouts/,
/// and the most of it read (a 12-month planner's is about 14 KB)
const INI_WORD: &str = "grimoire-planner";
const INI_MAJOR: u32 = 1;
const INI_NAME: &str = "planner.ini";
const INI_MAX: usize = 256 * 1024;
/// the most notes pages a spec makes (the sheet's stepper's top)
const NOTES_MAX: u8 = 20;

/// A planner with Grimoire's own planner layouts (the "planner-<kind>" presets; plain paper for one this build
/// lacks): from today's month, 12 months, weeks from Monday, every kind on, one Notes page, the days named.
pub fn planner_default_spec(today: CivilDate) -> PlannerSpec {
    let mut kinds: [Option<LytDoc>; 6] = Default::default();
    for (k, word) in PLANNER_KINDS.iter().enumerate() {
        kinds[k] = Some(lyt_preset(&format!("planner-{word}")).unwrap_or_else(|| lyt_new("paper")));
    }
    let ok = civil_valid(today.y, today.m as u32, 1);
    PlannerSpec {
        start_y: if ok { today.y } else { 2027 },
        start_m: if ok { today.m } else { 1 },
        months: PLANNER_MONTHS_MAX,
        week_start: CAL_MONDAY,
        kinds,
        notes_pages: 1,
        name_days: true,
    }
}

// ---- the span and the order of the pages ----

/// What a spec's dates come to: its first and last day, its months, and the week's first day (Monday or Sunday).
#[derive(Clone, Copy, Debug)]
struct Span {
    first: CivilDate,
    last: CivilDate,
    months: u8,
    week_start: u8,
}

fn week_start_of(ws: u8) -> u8 {
    if ws % 7 == CAL_SUNDAY {
        CAL_SUNDAY
    } else {
        CAL_MONDAY
    }
}

/// None for a spec no planner can be made of: a month or a year out of range, no months or more than 12, or a
/// span past December 9999.
fn span(spec: &PlannerSpec) -> Option<Span> {
    if !civil_valid(spec.start_y, spec.start_m as u32, 1) || spec.months == 0 || spec.months > PLANNER_MONTHS_MAX {
        return None;
    }
    let end = spec.start_y as i64 * 12 + (spec.start_m as i64 - 1) + (spec.months as i64 - 1);
    if end > CAL_YEAR_MAX as i64 * 12 + 11 {
        return None;
    }
    let (ey, em) = civil_add_months(spec.start_y, spec.start_m, spec.months as i32 - 1);
    Some(Span {
        first: CivilDate { y: spec.start_y, m: spec.start_m, d: 1 },
        last: CivilDate { y: ey, m: em, d: civil_days_in_month(ey, em) },
        months: spec.months,
        week_start: week_start_of(spec.week_start),
    })
}

/// The pages of a planner, in order (DESIGN 1.5): Index, Year, then each month's page followed by its weeks, each
/// week followed by its days inside the span (a week belongs to the month holding its first day; the first month
/// also takes the week holding its 1st); with Weeks off the days follow their month; Notes last. A kind that is
/// off is left out. (kind, date) pairs: the year's date is the span's first day, a month's its 1st, a week's its
/// first day.
fn order(sp: &Span, on: [bool; 6], notes_pages: u8) -> Vec<(usize, Option<CivilDate>)> {
    let mut out = Vec::new();
    if on[K_INDEX] {
        out.push((K_INDEX, None));
    }
    if on[K_YEAR] {
        out.push((K_YEAR, Some(sp.first)));
    }
    let (d0, d1) = (civil_days(sp.first), civil_days(sp.last));
    let in_span = |d: CivilDate| (d0..=d1).contains(&civil_days(d));
    // every week touching the span, by the month (0-based, of the span) it belongs to
    let mut weeks: Vec<(usize, CivilDate)> = Vec::new();
    let mut w = civil_week_start(sp.first, sp.week_start);
    while civil_days(w) <= d1 {
        let mi = if civil_days(w) < d0 { 0 } else { ((w.y - sp.first.y) * 12 + w.m as i32 - sp.first.m as i32) as usize };
        weeks.push((mi, w));
        w = civil_add_days(w, 7);
    }
    for mi in 0..sp.months as usize {
        let (y, m) = civil_add_months(sp.first.y, sp.first.m, mi as i32);
        if on[K_MONTH] {
            out.push((K_MONTH, Some(CivilDate { y, m, d: 1 })));
        }
        if on[K_WEEK] {
            for &(_, w) in weeks.iter().filter(|(wm, _)| *wm == mi) {
                out.push((K_WEEK, Some(w)));
                if on[K_DAY] {
                    for i in 0..7 {
                        let d = civil_add_days(w, i);
                        if in_span(d) {
                            out.push((K_DAY, Some(d)));
                        }
                    }
                }
            }
        } else if on[K_DAY] {
            for d in 1..=civil_days_in_month(y, m) {
                out.push((K_DAY, Some(CivilDate { y, m, d })));
            }
        }
    }
    if on[K_NOTES] {
        for _ in 0..notes_pages.min(NOTES_MAX) {
            out.push((K_NOTES, None));
        }
    }
    out
}

/// A page's key in the page map: what planner.ini writes after `page.<pid>=` (`day:2027-01-04`, `week:2026-12-28`,
/// `month:2027-01`, `year:2027`, `index:-`, `notes:-`).
fn page_key(kind: usize, date: Option<CivilDate>) -> String {
    let unit = PLANNER_KINDS[kind];
    match (kind, date) {
        (K_DAY | K_WEEK, Some(d)) => format!("{unit}:{}", civil_text(d)),
        (K_MONTH, Some(d)) => format!("{unit}:{}", civil_month_text(d.y, d.m)),
        (K_YEAR, Some(d)) => format!("{unit}:{:04}", d.y),
        _ => format!("{unit}:-"),
    }
}

// ---- targets to pages ----

/// Where the targets a layout's link slots name go (DESIGN 2.5): `day:`, `week:`, `month:`, `year:`, `index` and
/// `notes` to the first page of that kind and date. A week with no week page goes to its first day in the span;
/// `year:YYYY` to the year page for any year the span touches. Anything else goes nowhere.
#[derive(Default)]
struct Pages {
    /// "day:2027-01-04", "week:...", "month:2027-01", "year", "index", "notes" to a page (an index, or a pid)
    map: HashMap<String, usize>,
    /// the years the span touches
    years: (i32, i32),
}

impl Pages {
    /// The first page added for a key keeps it.
    fn add(&mut self, kind: usize, date: Option<CivilDate>, page: usize) {
        let key = match kind {
            K_INDEX | K_YEAR | K_NOTES => PLANNER_KINDS[kind].to_string(),
            _ => page_key(kind, date),
        };
        self.map.entry(key).or_insert(page);
    }
    fn get(&self, key: &str) -> Option<usize> {
        self.map.get(key).copied()
    }
    fn find(&self, target: &str) -> Option<usize> {
        if target == "index" || target == "notes" {
            return self.get(target);
        }
        let (unit, rest) = target.split_once(':')?;
        match unit {
            "day" => {
                civil_parse(rest)?;
                self.get(target)
            }
            "month" => {
                civil_parse_month(rest)?;
                self.get(target)
            }
            "year" => {
                let y = (rest.len() == 4 && rest.bytes().all(|c| c.is_ascii_digit())).then(|| rest.parse::<i32>().ok()).flatten()?;
                (self.years.0..=self.years.1).contains(&y).then(|| self.get("year")).flatten()
            }
            "week" => {
                let w = civil_parse(rest)?;
                self.get(target).or_else(|| (0..7).find_map(|i| self.get(&format!("day:{}", civil_text(civil_add_days(w, i))))))
            }
            _ => None,
        }
    }
}

/// The link slots one page's layout gives, as records to other pages: each target resolved (`find`), a target with
/// no page and one that is the page itself left out (the active tab: pdflinks_valid refuses a link to its own page),
/// each area clamped to the page (one with nothing left on it left out), and a second slot to the same page over the
/// same area (within pdflinks' 2 px) left out, as pdflinks_fill would count it the same link. So what is planned is
/// exactly what the fill adds.
fn resolve(slots: &[LytLink], src: usize, pw: i32, ph: i32, find: &dyn Fn(&str) -> Option<usize>) -> Vec<(usize, Rect)> {
    let mut out: Vec<(usize, Rect)> = Vec::new();
    for l in slots {
        let Some(dst) = find(&l.target) else { continue };
        if dst == src {
            continue;
        }
        let Some(area) = crate::pdflinks::page_area(l.rect, pw, ph) else { continue };
        if out.iter().any(|&(d, r)| d == dst && crate::pdflinks::same_area(r, area)) {
            continue;
        }
        out.push((dst, area));
    }
    out
}

// ---- the plan ----

/// The plan with the page's link slots from lyt_links at this size and density (the New planner sheet passes the
/// size planner_create makes and store_dpi(): the dpi the editor draws at, so the drawn tabs and their link areas
/// agree).
pub fn planner_plan(spec: &PlannerSpec, page_w: i32, page_h: i32, dpi: f32) -> Result<PlannerPlan, PlannerErr> {
    planner_plan_with(spec, page_w, page_h, dpi, &|d, v| lyt_links(d, v, page_w, page_h, dpi))
}

// A word a layout's head gives (names.index, names.notes), else the one in the language in use.
fn head_word(doc: &LytDoc, key: &str, fallback: &str) -> String {
    match doc.head(key).map(str::trim) {
        Some(w) if !w.is_empty() => w.to_string(),
        _ => fallback.to_string(),
    }
}

/// the same with the link slots given by `links` (tests); planner_plan passes lyt_links
pub fn planner_plan_with(
    spec: &PlannerSpec,
    page_w: i32,
    page_h: i32,
    _dpi: f32,
    links: &dyn Fn(&LytDoc, &LytVars) -> Vec<LytLink>,
) -> Result<PlannerPlan, PlannerErr> {
    let sp = span(spec).ok_or(PlannerErr::NoPages)?;
    let mut plan = PlannerPlan::default();
    // Each kind's layout with the planner's first day of the week (its weeks, week numbers and weekday cells count
    // as the planner's do), checked, one copy of each.
    let mut lay: [Option<usize>; 6] = [None; 6];
    let mut keys: Vec<u64> = Vec::new();
    for (k, doc) in spec.kinds.iter().enumerate() {
        let Some(doc) = doc else { continue };
        let mut d = doc.clone();
        d.set_head("weekstart", if sp.week_start == CAL_SUNDAY { "6" } else { "0" });
        if lyt_check(&d).is_err() || lyt_newer(&d) {
            return Err(PlannerErr::Layout(k as u8));
        }
        let key = lyt_key(&d);
        lay[k] = Some(match keys.iter().position(|&x| x == key) {
            Some(i) => i,
            None => {
                keys.push(key);
                plan.layouts.push(d);
                plan.layouts.len() - 1
            }
        });
    }
    plan.notes_layout = lay[K_NOTES];
    let drafts = order(&sp, lay.map(|l| l.is_some()), spec.notes_pages);
    if drafts.is_empty() {
        return Err(PlannerErr::NoPages);
    }
    if drafts.len() > STORE_MAX_PAGES {
        return Err(PlannerErr::Pages(drafts.len()));
    }
    // the pages, their bindings and names
    let start = civil_month_text(sp.first.y, sp.first.m);
    let months = sp.months.to_string();
    let year_name = if sp.first.y == sp.last.y { sp.first.y.to_string() } else { format!("{}-{}", sp.first.y, sp.last.y) };
    let mut pages_of = Pages { years: (sp.first.y, sp.last.y), ..Default::default() };
    let mut notes_named = false;
    if plan.pages.try_reserve(drafts.len()).is_err() {
        return Err(PlannerErr::Pages(drafts.len()));
    }
    for (i, &(kind, date)) in drafts.iter().enumerate() {
        let layout = lay[kind].unwrap_or(0);
        let doc = &plan.layouts[layout];
        let mut vars = LytVars::default();
        vars.set("unit", PLANNER_KINDS[kind]);
        if let Some(d) = date {
            vars.set("date", &civil_text(d));
        }
        // (every page: the tabs of any page name the span's months)
        vars.set("start", &start);
        vars.set("months", &months);
        let name = match kind {
            K_INDEX => head_word(doc, "names.index", c_("planner", "Index")),
            K_YEAR => year_name.clone(),
            K_MONTH => lyt_format(doc, &vars, "fmt.month"),
            K_WEEK => lyt_format(doc, &vars, "fmt.weekname"),
            K_DAY if spec.name_days => lyt_format(doc, &vars, "fmt.day"),
            K_NOTES if !notes_named => {
                notes_named = true;
                head_word(doc, "names.notes", c_("planner", "Notes"))
            }
            _ => String::new(),
        };
        pages_of.add(kind, date, i);
        plan.pages.push(PlannerPage { kind: kind as u8, date, layout, vars, name });
    }
    // The Index pages' rows: the year, each month, the notes (label|target|page number from 1).
    let mut rows: Vec<String> = Vec::new();
    for (i, p) in plan.pages.iter().enumerate() {
        let target = match (p.kind as usize, p.date) {
            (K_YEAR, Some(d)) => format!("year:{:04}", d.y),
            (K_MONTH, Some(d)) => format!("month:{}", civil_month_text(d.y, d.m)),
            (K_NOTES, _) if !p.name.is_empty() => "notes".to_string(),
            _ => continue,
        };
        rows.push(format!("{}|{}|{}", p.name.replace('|', " "), target, i + 1));
    }
    for p in plan.pages.iter_mut().filter(|p| p.kind as usize == K_INDEX) {
        for (n, row) in rows.iter().enumerate() {
            p.vars.set(&format!("idx.{}", n + 1), row);
        }
    }
    // the links, page by page
    let mut most = 0usize;
    for (i, p) in plan.pages.iter().enumerate() {
        if i % 16 == 15 {
            work_pump();
        }
        let slots = links(&plan.layouts[p.layout], &p.vars);
        let mine = resolve(&slots, i, page_w, page_h, &|t| pages_of.find(t));
        most = most.max(mine.len());
        if plan.links.try_reserve(mine.len()).is_err() {
            return Err(PlannerErr::Links(plan.links.len() + mine.len()));
        }
        plan.links.extend(mine.into_iter().map(|(dst, rect)| PlannerLink { src: i, dst, rect }));
    }
    if plan.links.len() > PLANNER_LINKS_MAX {
        return Err(PlannerErr::Links(plan.links.len()));
    }
    if most > PLANNER_PAGE_LINKS_MAX {
        return Err(PlannerErr::PageLinks(most));
    }
    Ok(plan)
}

// ---- planner.ini ----

/// planner.ini of the notebook folder `dir`.
fn ini_path_in(dir: &str) -> String {
    format!("{dir}/{LYT_DIR}/{INI_NAME}")
}

fn ini_path(id: &str) -> Option<String> {
    let mut dir = String::new();
    (store_notebook_dir(id, &mut dir, 600) == 0).then(|| ini_path_in(&dir))
}

/// What planner.ini says: the span, the week's first day, and each page id's key.
#[derive(Debug, Default)]
struct Ini {
    first: CivilDate,
    months: u8,
    week_start: u8,
    /// open=today: the planner opens on today's page
    open_today: bool,
    /// pid to its key ("day:2027-01-04")
    pages: HashMap<u32, String>,
}

/// planner.ini's text, as planner_create writes it.
fn ini_text(sp: &Span, keys: &[(u32, String)]) -> String {
    let mut t = format!(
        "{INI_WORD} {INI_MAJOR}\nstart={}\nmonths={}\nweekstart={}\nopen=today\n",
        civil_month_text(sp.first.y, sp.first.m),
        sp.months,
        if sp.week_start == CAL_SUNDAY { 6 } else { 0 }
    );
    for (pid, key) in keys {
        t.push_str(&format!("page.{pid}={key}\n"));
    }
    t
}

/// A page key as written (`unit:date`), checked: its unit known and its date in that unit's form.
fn key_ok(key: &str) -> bool {
    let Some((unit, date)) = key.split_once(':') else { return false };
    match unit {
        "index" | "notes" => date == "-",
        "year" => date.len() == 4 && date.bytes().all(|c| c.is_ascii_digit()),
        "month" => civil_parse_month(date).is_some(),
        "week" | "day" => civil_parse(date).is_some(),
        _ => false,
    }
}

/// planner.ini read: None when it is missing, not a plain file, over its cap, of another major, or without a span.
/// Lines this version does not know are skipped (a newer minor's), and so are page lines that do not read.
fn ini_read(path: &str) -> Option<Ini> {
    let text = read_file_max(path, INI_MAX)?;
    let text = std::str::from_utf8(&text).ok()?;
    let mut lines = text.lines();
    let head = lines.next()?.trim_end_matches('\r');
    let major = head.strip_prefix(INI_WORD)?.strip_prefix(' ')?;
    if major.parse::<u32>().ok()? != INI_MAJOR {
        return None;
    }
    let mut ini = Ini::default();
    let mut start = None;
    for line in lines {
        let line = line.trim_end_matches('\r');
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "start" => start = civil_parse_month(v),
            "months" => ini.months = v.parse::<u8>().ok().filter(|&m| (1..=PLANNER_MONTHS_MAX).contains(&m)).unwrap_or(0),
            "weekstart" => ini.week_start = if v == "6" { CAL_SUNDAY } else { CAL_MONDAY },
            "open" => ini.open_today = v == "today",
            _ => {
                if let Some(pid) = k.strip_prefix("page.").and_then(|p| p.parse::<u32>().ok()).filter(|&p| p > 0) {
                    if key_ok(v) {
                        ini.pages.insert(pid, v.to_string());
                    }
                }
            }
        }
    }
    let (y, m) = start?;
    if ini.months == 0 {
        return None;
    }
    ini.first = CivilDate { y, m, d: 1 };
    Some(ini)
}

impl Ini {
    fn span(&self) -> Option<Span> {
        span(&PlannerSpec { start_y: self.first.y, start_m: self.first.m, months: self.months, week_start: self.week_start, ..Default::default() })
    }
    /// The page map over nb's pages that planner.ini names, in notebook order: targets to page ids.
    fn pages(&self, nb: &NotebookInfo) -> Pages {
        let sp = self.span();
        let mut p = Pages { years: sp.map_or((0, -1), |s| (s.first.y, s.last.y)), ..Default::default() };
        for &pid in &nb.page_ids {
            let Some(key) = self.pages.get(&pid) else { continue };
            let Some((unit, date)) = key.split_once(':') else { continue };
            let Some(kind) = PLANNER_KINDS.iter().position(|&w| w == unit) else { continue };
            match kind {
                K_INDEX | K_YEAR | K_NOTES => p.add(kind, None, pid as usize),
                _ => {
                    p.map.entry(format!("{unit}:{date}")).or_insert(pid as usize);
                }
            }
        }
        p
    }
}

/// The page for `today` among pages keyed as the page map keys them: its day's, else its week's (weeks from
/// `week_start`), else its month's.
fn today_in(today: CivilDate, week_start: u8, find: &dyn Fn(&str) -> Option<usize>) -> Option<usize> {
    find(&page_key(K_DAY, Some(today)))
        .or_else(|| find(&page_key(K_WEEK, Some(civil_week_start(today, week_start)))))
        .or_else(|| find(&page_key(K_MONTH, Some(today))))
}

pub fn planner_is_planner(nb: &str) -> bool {
    use std::io::Read;
    let Some(path) = ini_path(nb) else { return false };
    let Ok((f, _)) = open_read_nofollow(&path) else { return false };
    let mut head = Vec::with_capacity(32);
    if f.take(32).read_to_end(&mut head).is_err() {
        return false;
    }
    // (any major: a newer planner is a planner too, whose page map this version does not read)
    let Some(rest) = head.strip_prefix(INI_WORD.as_bytes()).and_then(|r| r.strip_prefix(b" ")) else { return false };
    let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    digits > 0 && matches!(rest.get(digits), None | Some(b'\n') | Some(b'\r'))
}

/// index of today's page (day, else week, else month holding it), when the notebook is a planner that opens on
/// today (planner.ini open=today): the editor opens it there, unless a page was asked for (a link, a search)
pub fn planner_today_page(nb: &NotebookInfo, today: CivilDate) -> Option<i32> {
    let ini = ini_read(&ini_path(nb.id.as_str())?)?;
    if !ini.open_today {
        return None;
    }
    let pages = ini.pages(nb);
    let pid = today_in(today, ini.week_start, &|k| pages.get(k))? as u32;
    nb.page_ids.iter().position(|&p| p == pid).map(|i| i as i32)
}

// ---- writing a planner ----

/// A fresh id for the planner: one no notebook and no work folder has (store_make_id's, as an import's).
fn fresh_id() -> Option<String> {
    let mut id = String::new();
    for _ in 0..8 {
        store_make_id(&mut id);
        let mut dir = String::new();
        if store_notebook_dir(&id, &mut dir, 600) != 0 {
            continue;
        }
        let work = format!("{}/notebooks/.import-{}", store_root(), id);
        if std::fs::symlink_metadata(&dir).is_err() && std::fs::symlink_metadata(&work).is_err() {
            return Some(id);
        }
    }
    None
}

/// The pages and files of a planner, written into its work folder (notebooks/.import-<id>), in the order DESIGN
/// 1.5 gives. Err(()) at the first failure (the caller removes the folder).
#[allow(clippy::too_many_arguments)]
fn write_work(plan: &PlannerPlan, sp: &Span, work: &str, id: &str, nb: &mut NotebookInfo, pw: i32, ph: i32, fail_at: u8) -> Result<(), ()> {
    let check = |ok: bool, what: &str| -> Result<(), ()> {
        if !ok {
            qlog!("planner: %s: %s could not be written; nothing made", id, what);
            return Err(());
        }
        Ok(())
    };
    check(mkdir_p(&format!("{work}/{LYT_DIR}")) == 0, "its layouts folder")?;
    // the layouts, each claimed in the notebook being made (content-keyed: their ids)
    let mut ids: Vec<u32> = Vec::with_capacity(plan.layouts.len());
    for doc in &plan.layouts {
        let id = lyt_claim_in(work, doc);
        check(id.is_some(), "a layout")?;
        ids.push(id.unwrap_or(0));
    }
    // the pages, pids from 1 as the store numbers them
    let n = plan.pages.len();
    for (i, pg) in plan.pages.iter().enumerate() {
        let Some(&lid) = ids.get(pg.layout) else { return check(false, "a page") };
        let role = if pg.kind as usize == K_NOTES { LYT_ROLE_REPEAT } else { LYT_ROLE_FIXED };
        let mut p = page_new(pw, ph, paper_layout(role, lid));
        p.nb.set(id);
        let ok = lyt_page_set(&mut p, lid, role, &plan.layouts[pg.layout], Some(&pg.vars)) && store_write_page_in(work, i as u32 + 1, &p) == 0;
        page_free(p);
        check(ok, "a page")?;
        work_pump();
    }
    check(fail_at != 1, "a test's page")?;
    // (a) the notebook in memory first: doclinks_save_in keeps only links whose pages are in nb.page_ids. Its own
    // paper, what pages added anywhere later get, is the Notes layout (repeating), or Blank with Notes off.
    nb.paper = plan.notes_layout.and_then(|i| ids.get(i)).map_or(PAPER_BLANK, |&lid| paper_layout(LYT_ROLE_REPEAT, lid));
    nb.page_ids = (1..=n as u32).collect();
    nb.next_page_id = n as u32 + 1;
    nb.page_w = pw;
    nb.page_h = ph;
    // (b) the document links, through pdflinks.rs as an import's
    let mut order = vec![0u32; n];
    let recs: Vec<DocRecord> = plan
        .links
        .iter()
        .map(|l| {
            let index = order[l.src];
            order[l.src] += 1;
            DocRecord { src: l.src as u32 + 1, dst: l.dst as u32 + 1, rect: l.rect, quad: None, index }
        })
        .collect();
    let mut dl = DocLinks::default();
    let have = |pid: u32| pid >= 1 && pid as usize <= n;
    let st = pdflinks_fill(&mut dl, &recs, pw, ph, &have, &|_, _| false);
    let water = pdflinks_water(&mut dl);
    // (c) every planned link is in the file, or nothing is made
    let all = st.added == plan.links.len() && st.invalid == 0 && st.same == 0 && st.full == 0 && water == 0;
    check(all, "every link")?;
    check(doclinks_save_in(work, &mut dl, nb) == 0 && dl.links.len() == plan.links.len(), "doclinks.ini")?;
    // (d) the pages' names: nav.ini, written as pdfimport.rs fold_links writes it (a copy of its small writer:
    // nav_save writes only a notebook in the store)
    let mut nav = Nav::default();
    nav_init(&mut nav);
    for (i, pg) in plan.pages.iter().enumerate() {
        if !pg.name.is_empty() {
            nav_set_name(&mut nav, i as u32 + 1, &pg.name);
        }
    }
    let mut ini: Vec<u8> = b"# Grimoire: page names\n".to_vec();
    let mut named = 0;
    for &pid in &nb.page_ids {
        let name = nav_name(&nav, pid);
        if !name.is_empty() {
            ini.extend_from_slice(format!("name.{pid}={name}\n").as_bytes());
            named += 1;
        }
    }
    nav_free(&mut nav);
    check(named == 0 || write_file_atomic(&format!("{work}/nav.ini"), &ini) == 0, "nav.ini")?;
    // (e) planner.ini: the span and the page map
    let keys: Vec<(u32, String)> = plan.pages.iter().enumerate().map(|(i, p)| (i as u32 + 1, page_key(p.kind as usize, p.date))).collect();
    check(write_file_atomic(&ini_path_in(work), ini_text(sp, &keys).as_bytes()) == 0, "planner.ini")?;
    check(fail_at != 2, "a test's notebook.ini")?;
    // (f) notebook.ini last: a work folder holding it is whole
    let today = calendar_today();
    let at: HashMap<&str, usize> = keys.iter().enumerate().rev().map(|(i, (_, k))| (k.as_str(), i)).collect();
    nb.last_page = today_in(today, sp.week_start, &|k| at.get(k).copied()).map_or(0, |i| i as i32);
    check(store_write_info_in(work, nb) == 0, "notebook.ini")
}

/// A planner's work folder removed: its layouts/ first (the import's remover takes the files of a work folder and
/// its bg/ only), then the rest as an import's.
fn discard(work: &str) {
    let lay = format!("{work}/{LYT_DIR}");
    if std::fs::symlink_metadata(&lay).is_ok_and(|m| m.is_dir()) {
        remove_work_dir(std::path::Path::new(&lay), &[]);
    }
    crate::bgwork_template::remove_work_public(work);
}

/// Tests: makes planner_create fail where `at` says (1: after the pages, 2: before notebook.ini), 0 for never.
#[doc(hidden)]
pub fn planner_test_fail_at(at: u8) {
    FAIL_AT.with(|f| f.set(at));
}
thread_local! {
    static FAIL_AT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

pub fn planner_create(plan: &PlannerPlan, name: &str, folder: &str, landscape: bool, out: &mut NotebookInfo) -> Result<(), PlannerErr> {
    if plan.pages.is_empty() || plan.pages.len() > STORE_MAX_PAGES {
        return Err(PlannerErr::Write);
    }
    // the span planner.ini keeps: from the year page's (or any dated page's) bindings
    let start = plan.pages.iter().find_map(|p| p.vars.get("start").and_then(civil_parse_month));
    let months = plan.pages.iter().find_map(|p| p.vars.get("months").and_then(|m| m.parse::<u8>().ok()));
    let ws = plan.layouts.first().map_or(CAL_MONDAY, |d| if d.head("weekstart") == Some("6") { CAL_SUNDAY } else { CAL_MONDAY });
    let sp = match (start, months) {
        (Some((y, m)), Some(n)) => span(&PlannerSpec { start_y: y, start_m: m, months: n, week_start: ws, ..Default::default() }),
        _ => None,
    };
    let Some(sp) = sp else { return Err(PlannerErr::Write) };
    let Some(id) = fresh_id() else { return Err(PlannerErr::Write) };
    let parent = format!("{}/notebooks", store_root());
    let work = format!("{parent}/.import-{id}");
    let mut final_ = String::new();
    if store_notebook_dir(&id, &mut final_, 600) != 0 || mkdir_p(&parent) != 0 || std::fs::create_dir(&work).is_err() {
        qlog!("planner: %s: its work folder could not be made; nothing made", &id);
        return Err(PlannerErr::Write);
    }
    let (pw, ph) = store_new_page_size(landscape);
    let mut nb = NotebookInfo::default();
    nb.id.set(&id);
    nb.name.set_cut(if name.is_empty() { tr("Untitled") } else { name });
    // (the Library folder the notebook names, which lists it, as an import's)
    if !folder.is_empty() && store_folder_valid(folder) {
        nb.folder.set_cut(folder);
    }
    nb.created = wall_time();
    nb.modified = nb.created;
    let t0 = now_ms();
    let fail_at = FAIL_AT.with(|f| f.get());
    if write_work(plan, &sp, &work, &id, &mut nb, pw, ph, fail_at).is_err() {
        discard(&work);
        return Err(PlannerErr::Write);
    }
    crate::bgwork_template::sync_dir_public(&format!("{work}/{LYT_DIR}"));
    crate::bgwork_template::sync_dir_public(&work);
    if let Err(e) = std::fs::rename(&work, &final_) {
        qlog!("planner: %s: could not move the notebook into place (%s); nothing made", &id, &strerror(e.raw_os_error().unwrap_or(0)));
        discard(&work);
        return Err(PlannerErr::Write);
    }
    crate::bgwork_template::sync_dir_public(&parent);
    if !nb.folder.is_empty() {
        store_add_folder(nb.folder.as_str());
    }
    library_changed();
    qlog!(
        "planner: notebook %s made: %d page(s), %d link(s), %d layout(s), in %d ms",
        &id,
        plan.pages.len() as i32,
        plan.links.len() as i32,
        plan.layouts.len() as i32,
        now_ms().wrapping_sub(t0) as i32
    );
    *out = nb;
    Ok(())
}

// ---- relinking pages whose layout changed ----

/// after a layout change on these pages (pid, its layout, its bindings), as the editor just set them: their doc links
/// are replaced by their new layout's slots (lyt_links at the notebook's page size and store_dpi()), targets resolved
/// through planner.ini's page map; every other page's links are untouched; doclinks.ini saved. No page file is read.
/// The links the given pages now have, or -1 (doclinks.ini unchanged then)
pub fn planner_relink(nb: &NotebookInfo, pages: &[(u32, std::sync::Arc<LytDoc>, LytVars)]) -> i32 {
    let (mut w, mut h) = (0, 0);
    store_notebook_page_size(nb, &mut w, &mut h);
    let dpi = store_dpi();
    planner_relink_with(nb, pages, &|d, v| lyt_links(d, v, w, h, dpi))
}

/// the same with the link slots given by `links` (tests); planner_relink passes lyt_links
pub fn planner_relink_with(
    nb: &NotebookInfo,
    pages: &[(u32, std::sync::Arc<LytDoc>, LytVars)],
    links: &dyn Fn(&LytDoc, &LytVars) -> Vec<LytLink>,
) -> i32 {
    let id = nb.id.as_str();
    let Some(ini) = ini_path(id).and_then(|p| ini_read(&p)) else {
        qlog!("planner: %s: its planner.ini does not read; its links are left as they are", id);
        return -1;
    };
    let mut dl = doclinks_load(id);
    if !dl.writable {
        return -1;
    }
    let (mut pw, mut ph) = (0, 0);
    store_notebook_page_size(nb, &mut pw, &mut ph);
    let map = ini.pages(nb);
    let changed: std::collections::HashSet<u32> = pages.iter().map(|(pid, _, _)| *pid).filter(|pid| nb.page_ids.contains(pid)).collect();
    // the given pages' links go; their new layout's slots come, resolved through the page map
    dl.retain(|l| !changed.contains(&l.pid));
    let mut recs: Vec<DocRecord> = Vec::new();
    for (pid, doc, vars) in pages {
        if !changed.contains(pid) {
            continue;
        }
        let slots = links(doc, vars);
        let mine = resolve(&slots, *pid as usize, pw, ph, &|t| map.find(t));
        for (k, (dst, rect)) in mine.into_iter().enumerate() {
            recs.push(DocRecord { src: *pid, dst: dst as u32, rect, quad: None, index: k as u32 });
        }
    }
    let have = |p: u32| nb.page_ids.contains(&p);
    let st = pdflinks_fill(&mut dl, &recs, pw, ph, &have, &|_, _| false);
    let water = pdflinks_water_keeping(&mut dl, &|l| !changed.contains(&l.pid));
    if doclinks_save(id, &mut dl, nb) != 0 {
        qlog!("planner: %s: its links could not be written; left as they were", id);
        return -1;
    }
    let now = dl.links.iter().filter(|l| changed.contains(&l.pid)).count();
    qlog!(
        "planner: %s: %d page(s) relinked: %d link(s) (%d refused, %d for room)",
        id,
        changed.len() as i32,
        now as i32,
        st.invalid as i32,
        (st.full + water) as i32
    );
    now as i32
}
