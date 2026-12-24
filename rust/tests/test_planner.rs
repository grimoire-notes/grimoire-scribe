// test_planner.rs: dated planners (#493, DESIGN 1.5 and 5.8): the order and count of a plan's pages for spans and
// week starts, its names in a language, every link slot resolved to a page (self-links, duplicates and unknown
// targets left out), the budgets' refusals, a planner written as a notebook and read back (pages, papers, names,
// planner.ini, doclinks.ini, the page for today), a failed write leaving nothing, the relink of changed pages only
// (no page file read), the Links bar's label, and the new strings' room. One test function: the store root is
// process-wide.
mod testlib;
use grimoire::prelude::*;
use std::sync::Arc;
use testlib::*;

const PW: i32 = 1860;
const PH: i32 = 2480;

fn day(y: i32, m: u8, d: u8) -> CivilDate {
    CivilDate { y, m, d }
}

/// The default spec for January 2027, Monday weeks, every kind on (the layouts the presets give, plain paper here
/// until lane A's).
fn spec_2027() -> PlannerSpec {
    let mut s = planner_default_spec(day(2027, 1, 1));
    s.start_y = 2027;
    s.start_m = 1;
    s
}

fn no_links(_: &LytDoc, _: &LytVars) -> Vec<LytLink> {
    Vec::new()
}

fn slot(x: i32, y: i32, w: i32, h: i32, target: &str) -> LytLink {
    LytLink { rect: Rect::new(x, y, w, h), target: target.to_string() }
}

/// What a planner's layouts give, roughly: a column of tabs at the right edge on every page (Index, Year, each month
/// of the span, Notes), a cell per day on a month page, and on a week page a cell per day of its week.
fn tabs(_: &LytDoc, v: &LytVars) -> Vec<LytLink> {
    let mut out = Vec::new();
    let (Some((y, m)), Some(n)) = (v.get("start").and_then(civil_parse_month), v.get("months").and_then(|n| n.parse::<i32>().ok())) else {
        return out;
    };
    let tab = |i: i32, t: &str| slot(PW - 130, 142 + i * 150, 130, 150, t);
    out.push(tab(0, "index"));
    out.push(tab(1, &format!("year:{y:04}")));
    for i in 0..n {
        let (yy, mm) = civil_add_months(y, m, i);
        out.push(tab(2 + i, &format!("month:{}", civil_month_text(yy, mm))));
    }
    out.push(tab(2 + n, "notes"));
    let date = v.get("date").and_then(civil_parse);
    match (v.get("unit"), date) {
        (Some("month"), Some(d)) => {
            for k in 1..=civil_days_in_month(d.y, d.m) {
                let r = slot(100 + (k as i32 % 7) * 220, 300 + (k as i32 / 7) * 300, 200, 280, &civil_text(day(d.y, d.m, k)));
                out.push(LytLink { target: format!("day:{}", r.target), ..r });
            }
        }
        (Some("week"), Some(d)) => {
            for k in 0..7 {
                out.push(slot(100, 300 + k * 300, 1500, 280, &format!("day:{}", civil_text(civil_add_days(d, k as i64)))));
            }
        }
        _ => {}
    }
    out
}

fn pages_of(p: &PlannerPlan, kind: u8) -> Vec<usize> {
    (0..p.pages.len()).filter(|&i| p.pages[i].kind == kind).collect()
}

fn find(p: &PlannerPlan, kind: u8, d: CivilDate) -> usize {
    p.pages.iter().position(|x| x.kind == kind && x.date == Some(d)).unwrap_or(usize::MAX)
}

// ---- the order ----

// A year from January 2027, weeks from Monday: Index, Year, then each month followed by its weeks, each week by its
// days; 433 pages (12 months, 53 weeks, 365 days, one Notes page); the first week is 2026-12-28's (holding the 1st),
// its days in the span only; every day once and in order; each page bound to its unit and date and to the span.
fn year_from_january() {
    let p = planner_plan_with(&spec_2027(), PW, PH, 300.0, &no_links).expect("a plan");
    check!(p.pages.len() == 433);
    let kinds: Vec<u8> = p.pages.iter().map(|x| x.kind).collect();
    check!(kinds[..12] == [0, 1, 2, 3, 4, 4, 4, 3, 4, 4, 4, 4]);
    check!(p.pages[3].date == Some(day(2026, 12, 28)) && p.pages[4].date == Some(day(2027, 1, 1)));
    check!(p.pages[7].date == Some(day(2027, 1, 4)) && p.pages[8].date == Some(day(2027, 1, 4)));
    check!(pages_of(&p, 2).len() == 12 && pages_of(&p, 3).len() == 53 && pages_of(&p, 4).len() == 365 && pages_of(&p, 5).len() == 1);
    check!(p.pages[432].kind == 5 && p.pages[0].kind == 0 && p.pages[1].date == Some(day(2027, 1, 1)));
    let days: Vec<i64> = pages_of(&p, 4).iter().map(|&i| civil_days(p.pages[i].date.unwrap())).collect();
    check!(days.windows(2).all(|w| w[1] == w[0] + 1) && days[0] == civil_days(day(2027, 1, 1)));
    // the last week starts 2027-12-27 and holds 2027-12-27..31 only
    let last = *pages_of(&p, 3).last().unwrap();
    check!(p.pages[last].date == Some(day(2027, 12, 27)) && p.pages[last + 5].date == Some(day(2027, 12, 31)) && p.pages[last + 6].kind == 5);
    // a week follows its month: February's page comes after the week of 2027-01-25 and its days
    let feb = find(&p, 2, day(2027, 2, 1));
    check!(p.pages[feb - 1].date == Some(day(2027, 1, 31)) && p.pages[feb + 1].date == Some(day(2027, 2, 1)) && p.pages[feb + 1].kind == 3);
    let v = &p.pages[8].vars;
    check!(v.get("unit") == Some("day") && v.get("date") == Some("2027-01-04") && v.get("start") == Some("2027-01") && v.get("months") == Some("12"));
    check!(p.pages[0].vars.get("date").is_none() && p.pages[0].vars.get("unit") == Some("index"));
    check!(p.pages[3].vars.get("unit") == Some("week") && p.pages[2].vars.get("unit") == Some("month"));
    // the Index page's rows: the year, the months, the notes, each with its page number
    let iv = &p.pages[0].vars;
    check!(iv.get("idx.1") == Some("2027|year:2027|2"));
    check!(iv.get("idx.2") == Some("January 2027|month:2027-01|3"));
    check!(iv.get("idx.14") == Some("Notes|notes|433") && iv.get("idx.15").is_none());
    // one copy of each layout, each with the planner's first day of the week
    check!(!p.layouts.is_empty() && p.layouts.len() <= 6 && p.layouts.iter().all(|d| d.head("weekstart") == Some("0")));
    check!(p.pages.iter().all(|x| x.layout < p.layouts.len()) && p.notes_layout.is_some());
}

// Weeks from Sunday: the first week is 2026-12-27's, still 53 of them, and the layouts say Sunday.
fn sunday_weeks() {
    let mut s = spec_2027();
    s.week_start = CAL_SUNDAY;
    let p = planner_plan_with(&s, PW, PH, 300.0, &no_links).expect("a plan");
    check!(p.pages.len() == 433 && p.pages[3].date == Some(day(2026, 12, 27)) && p.pages[4].date == Some(day(2027, 1, 1)));
    check!(p.pages[6].date == Some(day(2027, 1, 3)) && p.pages[6].kind == 3 && p.pages[5].date == Some(day(2027, 1, 2)));
    check!(p.layouts.iter().all(|d| d.head("weekstart") == Some("6")));
}

// From July 2027: the span crosses a new year (the year page is named "2027-2028"), holds 2028-02-29, and ends with
// June 2028.
fn july_to_june() {
    let mut s = spec_2027();
    s.start_m = 7;
    let p = planner_plan_with(&s, PW, PH, 300.0, &no_links).expect("a plan");
    check!(p.pages[1].name == "2027-2028");
    check!(find(&p, 4, day(2028, 2, 29)) != usize::MAX && find(&p, 4, day(2028, 6, 30)) != usize::MAX);
    check!(find(&p, 4, day(2028, 7, 1)) == usize::MAX && find(&p, 4, day(2027, 6, 30)) == usize::MAX);
    check!(pages_of(&p, 4).len() == 366 && pages_of(&p, 2).len() == 12);
    check!(p.pages[0].vars.get("idx.1") == Some("2027-2028|year:2027|2"));
}

// One month, Weeks off (days follow their month), Days off (weeks with no days), notes pages 0 and 3, every kind off.
fn spans_and_kinds_off() {
    let mut s = spec_2027();
    s.months = 1;
    let p = planner_plan_with(&s, PW, PH, 300.0, &no_links).expect("a plan");
    check!(p.pages.len() == 40 && pages_of(&p, 3).len() == 5 && pages_of(&p, 4).len() == 31);
    let mut w = spec_2027();
    w.kinds[3] = None;
    let p = planner_plan_with(&w, PW, PH, 300.0, &no_links).expect("a plan");
    check!(p.pages.len() == 380 && p.pages[2].kind == 2 && p.pages[3].date == Some(day(2027, 1, 1)) && p.pages[33].date == Some(day(2027, 1, 31)));
    check!(p.pages[34].kind == 2 && p.pages[34].date == Some(day(2027, 2, 1)));
    let mut d = spec_2027();
    d.kinds[4] = None;
    d.notes_pages = 3;
    let p = planner_plan_with(&d, PW, PH, 300.0, &no_links).expect("a plan");
    check!(p.pages.len() == 1 + 1 + 12 + 53 + 3 && pages_of(&p, 5).len() == 3);
    check!(p.pages[3].kind == 3 && p.pages[4].kind == 3 && p.pages[p.pages.len() - 3].kind == 5 && p.pages[p.pages.len() - 4].kind == 3);
    // only the first Notes page is named
    check!(!p.pages[p.pages.len() - 3].name.is_empty() && p.pages[p.pages.len() - 1].name.is_empty());
    let mut n = spec_2027();
    n.notes_pages = 0;
    let p = planner_plan_with(&n, PW, PH, 300.0, &no_links).expect("a plan");
    check!(p.pages.len() == 432 && p.notes_layout.is_some() && p.pages[0].vars.get("idx.14").is_none());
    let mut off = spec_2027();
    off.kinds = Default::default();
    check!(planner_plan_with(&off, PW, PH, 300.0, &no_links).err() == Some(PlannerErr::NoPages));
    let mut bad = spec_2027();
    bad.months = 0;
    check!(planner_plan_with(&bad, PW, PH, 300.0, &no_links).err() == Some(PlannerErr::NoPages));
    bad.months = 13;
    check!(planner_plan_with(&bad, PW, PH, 300.0, &no_links).err() == Some(PlannerErr::NoPages));
    let mut late = spec_2027();
    late.start_y = 9999;
    late.start_m = 2;
    check!(planner_plan_with(&late, PW, PH, 300.0, &no_links).err() == Some(PlannerErr::NoPages));
}

// Names: the year, each month ("January 2027"), each week ("Week 1, 2027"), each day when asked, the first Notes
// page and the Index, in English and in Spanish (the layouts' baked words); days unnamed when not asked.
fn names_in_two_languages() {
    i18n_set("en");
    let p = planner_plan_with(&spec_2027(), PW, PH, 300.0, &no_links).expect("a plan");
    check!(p.pages[0].name == "Index" && p.pages[1].name == "2027" && p.pages[2].name == "January 2027");
    check!(p.pages[7].name == "Week 1, 2027");
    let doc = &p.layouts[p.pages[8].layout];
    check!(!p.pages[8].name.is_empty() && p.pages[8].name == lyt_format(doc, &p.pages[8].vars, "fmt.day"));
    check!(p.pages[8].name == "Monday 4 January 2027");
    check!(p.pages[432].name == "Notes");
    let mut quiet = spec_2027();
    quiet.name_days = false;
    let q = planner_plan_with(&quiet, PW, PH, 300.0, &no_links).expect("a plan");
    check!(q.pages[8].name.is_empty() && q.pages[7].name == "Week 1, 2027");
    check!(i18n_set("es"));
    let e = planner_plan_with(&spec_2027(), PW, PH, 300.0, &no_links).expect("a plan");
    check!(e.pages[0].name == "\u{cd}ndice" && e.pages[2].name == "enero de 2027" && e.pages[7].name == "Semana 1, 2027");
    check!(e.pages[432].name == "Notas" && e.pages[8].name == "lunes, 4 de enero de 2027");
    check!(e.pages[0].vars.get("idx.2") == Some("enero de 2027|month:2027-01|3"));
    i18n_set("en");
}

// ---- links ----

// Every slot resolved to a page: a page's own tab left out (pdflinks refuses a link to its own page), a second slot to
// the same page over the same area (2 px) left out, unknown and out-of-span targets left out, a week with no week
// page to its first day in the span, year:YYYY to the year page for a year the span touches, areas clamped to the
// page and one with nothing on it left out.
fn links_resolved() {
    let p = planner_plan_with(&spec_2027(), PW, PH, 300.0, &tabs).expect("a plan");
    check!(p.links.iter().all(|l| l.src != l.dst && l.src < p.pages.len() && l.dst < p.pages.len()));
    // index, year and notes: 15 tabs less their own; months 14 and a cell per day; weeks 15 + 7 (their days in the
    // span); days 15
    let per = |i: usize| p.links.iter().filter(|l| l.src == i).count();
    check!(per(0) == 14 && per(1) == 14 && per(432) == 14);
    check!(per(2) == 14 + 31 && per(find(&p, 2, day(2027, 2, 1))) == 14 + 28);
    check!(per(3) == 15 + 3 && per(7) == 15 + 7 && per(8) == 15);
    check!(p.links.len() == 14 * 3 + 12 * 14 + 365 + 53 * 15 + (53 * 7 - 4 - 2) + 365 * 15);
    // the links in page order, a page's in its slots' order
    check!(p.links.windows(2).all(|w| w[0].src <= w[1].src));
    let jan = p.links.iter().find(|l| l.src == 0 && l.dst == 2).copied();
    check!(jan.is_some_and(|l| l.rect == Rect::new(PW - 130, 142 + 2 * 150, 130, 150)));
    // odd targets, on a one-month planner with Weeks off
    let mut s = spec_2027();
    s.months = 1;
    s.kinds[3] = None;
    let odd = |_: &LytDoc, v: &LytVars| -> Vec<LytLink> {
        if v.get("unit") != Some("year") {
            return Vec::new();
        }
        vec![
            slot(10, 10, 100, 100, "week:2026-12-28"),
            slot(11, 11, 100, 100, "week:2026-12-28"),
            slot(200, 10, 100, 100, "year:2027"),
            slot(300, 10, 100, 100, "year:2028"),
            slot(400, 10, 100, 100, "day:2027-02-30"),
            slot(500, 10, 100, 100, "day:2027-02-01"),
            slot(600, 10, 100, 100, "bogus"),
            slot(700, 10, 100, 100, "month:2027-01"),
            slot(PW + 50, 10, 100, 100, "index"),
            slot(PW - 40, 10, 100, 100, "notes"),
            slot(800, 10, 100, 100, "week:2027-01-11"),
        ]
    };
    let p = planner_plan_with(&s, PW, PH, 300.0, &odd).expect("a plan");
    let got: Vec<(usize, Rect)> = p.links.iter().map(|l| (l.dst, l.rect)).collect();
    let notes = p.pages.len() - 1;
    check!(
        got == vec![
            (3, Rect::new(10, 10, 100, 100)),
            (2, Rect::new(700, 10, 100, 100)),
            (notes, Rect::new(PW - 40, 10, 40, 100)),
            (3 + 10, Rect::new(800, 10, 100, 100)),
        ]
    );
}

// The budgets: more than 14,000 links refuses with the count, a page over 1,000 with its count (the total checked
// first), a layout made by a newer Grimoire with its kind. Nothing is written by a plan.
fn budgets_refuse() {
    let many = |_: &LytDoc, v: &LytVars| -> Vec<LytLink> {
        let Some(d) = v.get("date").and_then(civil_parse) else { return Vec::new() };
        (0..40).map(|k| slot(10 + k * 40, 10, 30, 30, &format!("day:{}", civil_text(civil_add_days(day(2027, 1, 1), (civil_days(d) + k as i64) % 300))))).collect()
    };
    let e = planner_plan_with(&spec_2027(), PW, PH, 300.0, &many).err();
    check!(matches!(e, Some(PlannerErr::Links(n)) if n > PLANNER_LINKS_MAX));
    let dense = |_: &LytDoc, v: &LytVars| -> Vec<LytLink> {
        if v.get("unit") != Some("index") {
            return Vec::new();
        }
        (0..1001).map(|k| slot((k % 40) * 40, (k / 40) * 40, 30, 30, "notes")).collect()
    };
    check!(planner_plan_with(&spec_2027(), PW, PH, 300.0, &dense).err() == Some(PlannerErr::PageLinks(1001)));
    let mut s = spec_2027();
    let mut newer = lyt_new("paper");
    newer.set_head("need", "a-feature-from-the-future");
    check!(lyt_newer(&newer));
    s.kinds[3] = Some(newer);
    check!(planner_plan_with(&s, PW, PH, 300.0, &no_links).err() == Some(PlannerErr::Layout(3)));
    s.kinds[3] = None;
    check!(planner_plan_with(&s, PW, PH, 300.0, &no_links).is_ok());
}

// ---- writing ----

fn notebooks_dir() -> String {
    format!("{}/notebooks", store_root())
}

fn entries() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(notebooks_dir()).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn make(plan: &PlannerPlan, name: &str, folder: &str) -> NotebookInfo {
    let mut nb = NotebookInfo::default();
    check!(planner_create(plan, name, folder, false, &mut nb).is_ok());
    let mut back = NotebookInfo::default();
    check!(store_load_info(nb.id.as_str(), &mut back) == 0);
    back
}

// A planner written and read back: its pages in order on their layouts (Notes repeating, the rest fixed), the
// notebook's own paper the Notes layout, its size the device's, its names in nav.ini, planner.ini's span and page map,
// doclinks.ini holding exactly the plan's links, the Library folder, nothing left in a work folder; the page it
// opens at is today's (the simulator's 2027-01-06 under sim; a planner of this month otherwise).
fn create_and_read_back() {
    let before = entries();
    let plan = planner_plan_with(&spec_2027(), PW, PH, 300.0, &tabs).expect("a plan");
    #[cfg(feature = "sim")]
    std::env::set_var("GRIMOIRE_SIM_TODAY", "2027-01-06");
    let nb = make(&plan, "Planner 2027", "Plans");
    check!(nb.page_ids.len() == 433 && nb.page_ids == (1..=433).collect::<Vec<u32>>() && nb.next_page_id == 434);
    check!(nb.name.as_str() == "Planner 2027" && nb.folder.as_str() == "Plans");
    check!(nb.page_w == PW && nb.page_h == PH);
    check!(paper_layout_role(nb.paper) == LYT_ROLE_REPEAT && paper_layout_id(nb.paper) != 0);
    for (i, pg) in plan.pages.iter().enumerate() {
        let k = store_page_paper(&nb, i as i32);
        let role = if pg.kind == 5 { LYT_ROLE_REPEAT } else { LYT_ROLE_FIXED };
        check!(paper_layout_role(k) == role && paper_layout_id(k) != 0);
    }
    check!(paper_layout_id(store_page_paper(&nb, 432)) == paper_layout_id(nb.paper));
    let mut nav = Nav::default();
    nav_init(&mut nav);
    check!(nav_load_names(nb.id.as_str(), &mut nav) >= 0);
    check!(nav_name(&nav, 1) == "Index" && nav_name(&nav, 3) == "January 2027" && nav_name(&nav, 8) == "Week 1, 2027");
    check!(plan.pages.iter().enumerate().all(|(i, p)| nav_name(&nav, i as u32 + 1) == p.name));
    nav_free(&mut nav);
    let dl = doclinks_load(nb.id.as_str());
    check!(dl.writable && dl.links.len() == plan.links.len());
    let same = dl.links.iter().zip(&plan.links).all(|(d, l)| d.pid == l.src as u32 + 1 && d.target == l.dst as u32 + 1 && d.area() == l.rect);
    check!(same);
    let ini = std::fs::read_to_string(format!("{}/{}/layouts/planner.ini", notebooks_dir(), nb.id.as_str())).unwrap_or_default();
    check!(ini.starts_with("grimoire-planner 1\nstart=2027-01\nmonths=12\nweekstart=0\nopen=today\n"));
    check!(ini.contains("\npage.1=index:-\n") && ini.contains("\npage.2=year:2027\n") && ini.contains("\npage.3=month:2027-01\n"));
    check!(ini.contains("\npage.4=week:2026-12-28\n") && ini.contains("\npage.5=day:2027-01-01\n") && ini.ends_with("\npage.433=notes:-\n"));
    check!(ini.lines().filter(|l| l.starts_with("page.")).count() == 433);
    check!(planner_is_planner(nb.id.as_str()));
    // today's page
    check!(planner_today_page(&nb, day(2027, 1, 6)) == Some(10));
    #[cfg(feature = "sim")]
    check!(nb.last_page == 10);
    #[cfg(not(feature = "sim"))]
    check!(nb.last_page == planner_today_page(&nb, calendar_today()).unwrap_or(0));
    let mut folders = Vec::new();
    store_list_folders(&mut folders);
    check!(folders.iter().any(|f| f == "Plans"));
    let after = entries();
    check!(after.len() == before.len() + 1 && after.iter().all(|e| !e.starts_with('.')) && after.contains(&nb.id.as_str().to_string()));
    #[cfg(feature = "sim")]
    std::env::remove_var("GRIMOIRE_SIM_TODAY");
    // a planner of this month opens at today's day page
    let today = calendar_today();
    let now = planner_plan_with(&planner_default_spec(today), PW, PH, 300.0, &no_links).expect("a plan");
    let nb2 = make(&now, "Now", "");
    let at = find(&now, 4, today);
    check!(at != usize::MAX && nb2.last_page == at as i32 && planner_today_page(&nb2, today) == Some(at as i32));
    check!(nb2.folder.is_empty() && doclinks_load(nb2.id.as_str()).links.is_empty());
}

// planner_create fails at a write (after the pages, or just before notebook.ini): nothing is made, no notebook and
// no work folder, and the Library lists what it did.
fn a_failed_write_leaves_nothing() {
    let plan = planner_plan_with(&spec_2027(), PW, PH, 300.0, &tabs).expect("a plan");
    let before = entries();
    let mut listed = Vec::new();
    store_list(&mut listed);
    for at in [1, 2] {
        planner_test_fail_at(at);
        let mut nb = NotebookInfo::default();
        check!(planner_create(&plan, "Broken", "", false, &mut nb) == Err(PlannerErr::Write));
        check!(nb.id.is_empty());
        check!(entries() == before);
    }
    planner_test_fail_at(0);
    let mut now = Vec::new();
    store_list(&mut now);
    check!(now.len() == listed.len());
    // an empty plan writes nothing either
    let mut nb = NotebookInfo::default();
    check!(planner_create(&PlannerPlan::default(), "Empty", "", false, &mut nb) == Err(PlannerErr::Write) && entries() == before);
}

// The page for today: its day's, else its week's, else its month's; None outside the span or for a notebook that is
// not a planner.
fn today_pages() {
    let mut s = spec_2027();
    s.kinds[4] = None;
    let plan = planner_plan_with(&s, PW, PH, 300.0, &no_links).expect("a plan");
    let nb = make(&plan, "Weeks", "");
    check!(planner_today_page(&nb, day(2027, 1, 6)) == Some(find(&plan, 3, day(2027, 1, 4)) as i32));
    check!(planner_today_page(&nb, day(2028, 1, 1)) == Some(find(&plan, 3, day(2027, 12, 27)) as i32));
    check!(planner_today_page(&nb, day(2026, 12, 31)) == Some(3));
    check!(planner_today_page(&nb, day(2028, 2, 1)).is_none());
    let mut m = spec_2027();
    m.kinds[3] = None;
    m.kinds[4] = None;
    let plan = planner_plan_with(&m, PW, PH, 300.0, &no_links).expect("a plan");
    let nb = make(&plan, "Months", "");
    check!(planner_today_page(&nb, day(2027, 3, 15)) == Some(find(&plan, 2, day(2027, 3, 1)) as i32));
    let mut plain = NotebookInfo::default();
    check!(store_create("Plain", "", PAPER_DOTS, &mut plain) == 0);
    check!(!planner_is_planner(plain.id.as_str()) && planner_today_page(&plain, day(2027, 1, 6)).is_none());
    check!(!planner_is_planner("no-such-notebook"));
}

// A relink after three day pages changed layout: their links are their new layout's (resolved through planner.ini),
// every other page's are byte for byte what they were, the count is theirs; no page file is opened (every page file
// unreadable meanwhile). A page the notebook lacks is skipped; a planner.ini that does not read refuses (-1).
fn relink_changes_only_those_pages() {
    let plan = planner_plan_with(&spec_2027(), PW, PH, 300.0, &tabs).expect("a plan");
    let nb = make(&plan, "Relink", "");
    let before = doclinks_load(nb.id.as_str());
    let dir = format!("{}/{}", notebooks_dir(), nb.id.as_str());
    let pages: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path().to_string_lossy().into_owned()).filter(|p| p.ends_with(".qpg")).collect();
    check!(pages.len() == 433);
    let mode = |p: &str, m: u32| {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(m));
    };
    for p in &pages {
        mode(p, 0o000);
    }
    let two = |_: &LytDoc, _: &LytVars| -> Vec<LytLink> { vec![slot(10, 10, 200, 100, "index"), slot(300, 10, 200, 100, "month:2027-03"), slot(600, 10, 200, 100, "nowhere")] };
    let changed: Vec<u32> = vec![9, 10, 11];
    let doc = Arc::new(lyt_new("paper"));
    let mut list: Vec<(u32, Arc<LytDoc>, LytVars)> = changed.iter().map(|&pid| (pid, doc.clone(), plan.pages[pid as usize - 1].vars.clone())).collect();
    list.push((9999, doc.clone(), LytVars::default()));
    let n = planner_relink_with(&nb, &list, &two);
    for p in &pages {
        mode(p, 0o644);
    }
    check!(n == 6);
    let after = doclinks_load(nb.id.as_str());
    let march = find(&plan, 2, day(2027, 3, 1)) as u32 + 1;
    for &pid in &changed {
        let got: Vec<(u32, Rect)> = doclinks_of(&after, pid).iter().map(|l| (l.target, l.area())).collect();
        check!(got == vec![(1, Rect::new(10, 10, 200, 100)), (march, Rect::new(300, 10, 200, 100))]);
    }
    let others = |dl: &DocLinks| -> Vec<DocLink> { dl.links.iter().filter(|l| !changed.contains(&l.pid)).cloned().collect() };
    check!(others(&before) == others(&after));
    check!(after.links.len() == before.links.len() - 3 * 15 + 6);
    // planner.ini gone: refused, doclinks.ini untouched
    let ini = format!("{dir}/layouts/planner.ini");
    let kept = std::fs::read(&ini).unwrap_or_default();
    let _ = std::fs::remove_file(&ini);
    let file_before = std::fs::read(format!("{dir}/doclinks.ini")).unwrap_or_default();
    check!(planner_relink_with(&nb, &list, &two) == -1);
    check!(std::fs::read(format!("{dir}/doclinks.ini")).unwrap_or_default() == file_before);
    let _ = std::fs::write(&ini, kept);
    // with lyt_links (lane B's slots; none until it lands): the pages keep only what their layout gives
    check!(planner_relink(&nb, &list[..1]) >= 0);
}

// ---- the Links bar and the strings ----

// "From the planner (%d)" names a planner's document links; a PDF's stay "From the PDF (%d)"; and both fit the row's
// name (about 786 px, Regular) and the header (about 1000 px, Bold) with 2,000 links in every language and theme.
fn links_bar_label() {
    let plan = planner_plan_with(&spec_2027(), PW, PH, 300.0, &tabs).expect("a plan");
    let nb = make(&plan, "Bar", "");
    let mut lb = LinkBar::default();
    linkbar_set_docs(&mut lb, &nb, &[(9, Rect::new(10, 10, 100, 100))], 300.0, false);
    check!(lb.docs_planner && lb.doc_links == 1);
    linkbar_set_docs(&mut lb, &nb, &[], 300.0, false);
    check!(!lb.docs_planner);
    let mut plain = NotebookInfo::default();
    check!(store_create("PDF", "", PAPER_DOTS, &mut plain) == 0);
    linkbar_set_docs(&mut lb, &plain, &[(plain.page_ids[0], Rect::new(10, 10, 100, 100))], 300.0, false);
    check!(!lb.docs_planner);
    ui_init(300.0);
    check!(font_init() == 0);
    // (test_i18n.rs's styles: each theme, and Classic in each font family)
    let styles = [(UiTheme::Gothic, 0), (UiTheme::Classic, 0), (UiTheme::Classic, 1), (UiTheme::Classic, 2), (UiTheme::Classic, 3), (UiTheme::Classic, 4), (UiTheme::Classic, 5), (UiTheme::Retro, 4)];
    for l in 0..i18n_language_count() {
        i18n_set(i18n_language_code(l).unwrap());
        for (th, fam) in styles {
            ui_set_theme(th);
            font_set_family(fam);
            // the row's name room (a chip of 878 less 18, the arrow's 60 and 14) and the header's
            for (label, room) in [(tr("From the planner (%d)"), 786), (tr("From the PDF (%d)"), 786)] {
                let t = cformat!(label, 2000);
                check!(font_measure(FontFace::Regular, ui_text_size(), &t) <= room);
                check!(font_measure(FontFace::Bold, ui_text_size(), &t) <= 1000);
            }
        }
    }
    font_set_family(0);
    ui_set_theme(UiTheme::Gothic);
    i18n_set("en");
}

// The toast a new planner opens with and the staying notice while it is made: one or two lines in a toast's room on
// the Scribe's screen, in every language; the sheet's refusals at their worst counts, two lines of the summary's
// width or fewer.
fn toasts_fit() {
    ui_init(300.0);
    check!(font_init() == 0);
    let room = ui_toast_room(Rect::new(0, 0, 1860, 2480));
    for l in 0..i18n_language_count() {
        i18n_set(i18n_language_code(l).unwrap());
        for t in [tr("Tap a tab with your finger to go there."), tr("Making your planner..."), tr("Couldn't make the planner (storage full?)")] {
            let n = font_wrap_lines(FontFace::Bold, ui_text_size(), t, room, None);
            check!((1..=2).contains(&n));
        }
        for t in [
            cformat!(tr("Too many links: %d of %d"), 99_999, PLANNER_LINKS_MAX as i32),
            cformat!(tr("Too many links on one page: %d of %d"), 99_999, PLANNER_PAGE_LINKS_MAX as i32),
            cformat!(tr("Too many pages: %d of %d"), 99_999, STORE_MAX_PAGES as i32),
            tr("Turn on at least one kind of page.").to_string(),
        ] {
            let n = font_wrap_lines(FontFace::Bold, ui_text_size(), &t, 1100, None);
            check!((1..=2).contains(&n));
        }
    }
    i18n_set("en");
}

// What lane A's store adds: each page's chunk holds its layout and its bindings, read back as the plan's. Skipped
// while the store is lane 0's stub (no chunk is written).
fn pages_carry_their_bindings() {
    let plan = planner_plan_with(&spec_2027(), PW, PH, 300.0, &no_links).expect("a plan");
    let nb = make(&plan, "Chunks", "");
    let mut p = None;
    let mut ok = 0;
    for i in [0usize, 2, 3, 8, 432] {
        if store_load_page(&nb, i as i32, PW, PH, &mut p) != 0 {
            continue;
        }
        let Some(pg) = p.take() else { continue };
        let Some(chunk) = lyt_chunk_get(&pg.tail) else { continue };
        ok += 1;
        let vars = lyt_vars_parse(&chunk.vars).unwrap_or_default();
        check!(vars.get("unit") == plan.pages[i].vars.get("unit") && vars.get("date") == plan.pages[i].vars.get("date"));
        check!(vars.get("start") == Some("2027-01") && chunk.id == paper_layout_id(pg.paper));
    }
    // (every page read carries its chunk now that the store writes it: integration, #493)
    check!(ok == 5);
}

// ---- the lanes together (integration, #493): the real presets, lyt_links and the store ----

// Links a plan gives each kind of page, and the most on one page.
fn per_kind(p: &PlannerPlan) -> ([usize; 6], usize, usize) {
    let mut kinds = [0usize; 6];
    let mut per = vec![0usize; p.pages.len()];
    for l in &p.links {
        kinds[p.pages[l.src].kind as usize] += 1;
        per[l.src] += 1;
    }
    let (most_at, most) = per.iter().copied().enumerate().max_by_key(|&(i, n)| (n, usize::MAX - i)).unwrap_or((0, 0));
    (kinds, most, most_at)
}

// DESIGN 1.5's worked count with the real presets and lyt_links: a year from January 2027, Monday weeks, every kind
// on, makes 433 pages on 6 layouts and 8,501 links: tabs 6,048, the Year page 377, months 448, weeks 521, days 1,093
// and the Index's 14 rows. The densest page is the Year page (390), under PLANNER_PAGE_LINKS_MAX. The same on the
// smaller and larger screens: the counts are the layouts', not the pixels'.
fn full_year_with_real_links() {
    for (w, h, dpi) in [(PW, PH, store_dpi()), (1404, 1872, 227.0), (1920, 2560, 300.0)] {
        let plan = planner_plan(&spec_2027(), w, h, dpi).expect("a plan");
        check!(plan.pages.len() == 433 && plan.layouts.len() == 6);
        let (kinds, most, most_at) = per_kind(&plan);
        let tabs: usize = plan.links.iter().filter(|l| matches!(plan.pages[l.dst].kind, 0..=2) && {
            // a tab: the column at the page's right edge
            l.rect.x >= w - lyt_mm_px(1200 + 500, dpi) - 2
        }).count();
        if plan.links.len() != 8501 || tabs != 6048 {
            eprintln!("  {w}x{h}: {} links, tabs {tabs}, per kind {kinds:?}, densest {most} on page {most_at}", plan.links.len());
        }
        check!(plan.links.len() == 8501 && tabs == 6048);
        check!(kinds == [14 + 13, 377 + 13, 448 + 12 * 13, 521 + 53 * 14, 1093 + 365 * 14, 14]);
        check!(most == 390 && most_at == 1 && most <= PLANNER_PAGE_LINKS_MAX);
    }
}

// A planner made by planner_create draws its tabs where its links are: on the Index, Year and March pages the tab
// column lyt_links gives at store_dpi() is in doclinks.ini rect for rect, except the page's own tab, which has no
// link and is drawn black (white text on a black fill); every doc link of the page is one of its layout's slots.
fn tabs_are_where_the_links_are() {
    let dpi = store_dpi();
    let plan = planner_plan(&spec_2027(), PW, PH, dpi).expect("a plan");
    let nb = make(&plan, "Tabs", "");
    let dl = doclinks_load(nb.id.as_str());
    let march = find(&plan, 2, day(2027, 3, 1));
    for (i, own) in [(0usize, "index".to_string()), (1, "year:2027".to_string()), (march, "month:2027-03".to_string())] {
        let mut p = None;
        check!(store_load_page(&nb, i as i32, PW, PH, &mut p) == 0);
        let Some(pg) = p else { continue };
        let Some((doc, vars)) = lyt_of_page(&pg) else {
            check!(false);
            continue;
        };
        let slots = lyt_links(&doc, &vars, nb.page_w, nb.page_h, dpi);
        let links = doclinks_of(&dl, i as u32 + 1);
        check!(!links.is_empty() && links.iter().all(|l| slots.iter().any(|s| s.rect == l.area())));
        let Some(me) = slots.iter().find(|s| s.target == own) else {
            check!(false);
            continue;
        };
        let column: Vec<&LytLink> = slots.iter().filter(|s| s.rect.x == me.rect.x && s.rect.w == me.rect.w).collect();
        check!(column.len() == 14);
        check!(links.iter().all(|l| l.area() != me.rect));
        check!(column.iter().filter(|s| s.target != own).all(|s| links.iter().any(|l| l.area() == s.rect)));
        // drawn: the own tab mostly black, the others mostly white
        let mut c = Canvas::default();
        check!(canvas_init(&mut c, PW, PH) == 0);
        check!(lyt_render(&mut c, &doc, &vars, PW, PH, Rect::new(0, 0, PW, PH), dpi));
        let black = |r: Rect| {
            let mut n = 0;
            for y in r.y..r.y + r.h {
                for x in r.x..r.x + r.w {
                    n += (c.px[(y * c.stride + x) as usize] == 0) as i32;
                }
            }
            n * 100 / (r.w * r.h).max(1)
        };
        check!(black(me.rect) > 60);
        check!(column.iter().filter(|s| s.target != own).all(|s| black(s.rect) < 40));
        canvas_free(&mut c);
    }
}

#[test]
fn test_planner() {
    let r = format!("{}/planner-{}", tl_tmp(), std::process::id());
    let _ = std::fs::remove_dir_all(&r);
    check!(store_init(&r) == 0);
    store_set_device(300.0, PW, PH);
    i18n_set("en");
    run!(year_from_january);
    run!(sunday_weeks);
    run!(july_to_june);
    run!(spans_and_kinds_off);
    run!(names_in_two_languages);
    run!(links_resolved);
    run!(budgets_refuse);
    run!(create_and_read_back);
    run!(a_failed_write_leaves_nothing);
    run!(today_pages);
    run!(relink_changes_only_those_pages);
    run!(links_bar_label);
    run!(toasts_fit);
    run!(pages_carry_their_bindings);
    run!(full_year_with_real_links);
    run!(tabs_are_where_the_links_are);
    let _ = std::fs::remove_dir_all(&r);
    done();
}
