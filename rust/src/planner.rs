//! planner.rs: dated planners (#493): a notebook made of Custom layout pages (an index, a year, months, weeks, days
//! and notes) for a span of months, its tabs and day cells real document links, its pages named; planner.ini, the
//! page for today, and the links of pages whose layout changed.

use crate::prelude::*;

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

#[allow(unused_variables)]
pub fn planner_default_spec(today: CivilDate) -> PlannerSpec {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    PlannerSpec::default()
}

#[allow(unused_variables)]
pub fn planner_plan(spec: &PlannerSpec, page_w: i32, page_h: i32, dpi: f32) -> Result<PlannerPlan, PlannerErr> {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    Err(PlannerErr::NoPages)
}

/// the same with the link slots given by `links` (tests); planner_plan passes lyt_links
#[allow(unused_variables)]
pub fn planner_plan_with(
    spec: &PlannerSpec,
    page_w: i32,
    page_h: i32,
    dpi: f32,
    links: &dyn Fn(&LytDoc, &LytVars) -> Vec<LytLink>,
) -> Result<PlannerPlan, PlannerErr> {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    Err(PlannerErr::NoPages)
}

#[allow(unused_variables)]
pub fn planner_create(plan: &PlannerPlan, name: &str, folder: &str, landscape: bool, out: &mut NotebookInfo) -> Result<(), PlannerErr> {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    Err(PlannerErr::Write)
}

#[allow(unused_variables)]
pub fn planner_is_planner(nb: &str) -> bool {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    false
}

/// index of today's page (day, else week, else month holding it), when the notebook is a planner
#[allow(unused_variables)]
pub fn planner_today_page(nb: &NotebookInfo, today: CivilDate) -> Option<i32> {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    None
}

/// after a layout change on these pages (pid, its layout, its bindings), as the editor just set them: their doc links
/// are replaced by their new layout's slots (lyt_links at the notebook's page size and store_dpi()), targets resolved
/// through planner.ini's page map; every other page's links are untouched; doclinks.ini saved. No page file is read.
/// The links the given pages now have, or -1 (doclinks.ini unchanged then)
#[allow(unused_variables)]
pub fn planner_relink(nb: &NotebookInfo, pages: &[(u32, std::sync::Arc<LytDoc>, LytVars)]) -> i32 {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    0
}

/// the same with the link slots given by `links` (tests); planner_relink passes lyt_links
#[allow(unused_variables)]
pub fn planner_relink_with(
    nb: &NotebookInfo,
    pages: &[(u32, std::sync::Arc<LytDoc>, LytVars)],
    links: &dyn Fn(&LytDoc, &LytVars) -> Vec<LytLink>,
) -> i32 {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    0
}
