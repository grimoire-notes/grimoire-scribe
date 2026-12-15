// test_layoutdraw.rs: Custom layouts drawn (#493, layoutdraw.rs): the drawing pure in its pixels, the e-ink rules of
// its primitive list and of its pixels, the names baked whatever the language, whole cells, the schedule's, the
// month's and the tabs' rules, the link slots, the cost guard, newer and unknown things, previews, the fingerprint
// and its samples, goldens of the samples' pixels, and (with GRIMOIRE_LAYOUT_PGM_DIR) pictures of four presets.
#![allow(clippy::needless_range_loop)]
mod testlib;
use grimoire::prelude::*;
use testlib::*;

const RECORDING_HOST: bool = cfg!(all(target_arch = "aarch64", target_os = "macos"));
const W: i32 = LYT_SAMPLE_W;
const H: i32 = LYT_SAMPLE_H;

fn parse(t: &str) -> LytDoc {
    match lyt_parse(t.as_bytes()) {
        Ok(d) => d,
        Err(e) => panic!("{e:?} for\n{t}"),
    }
}
fn vars(t: &str) -> LytVars {
    lyt_vars_parse(t.as_bytes()).expect("bindings")
}
fn canvas(w: i32, h: i32, gray: u8) -> Canvas {
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, w, h), 0);
    canvas_fill(&mut c, Rect { x: 0, y: 0, w, h }, gray);
    c
}
fn whole(w: i32, h: i32) -> Rect {
    Rect { x: 0, y: 0, w, h }
}
fn render(doc: &LytDoc, v: &LytVars, w: i32, h: i32, dpi: f32) -> Canvas {
    let mut c = canvas(w, h, 7);
    lyt_render(&mut c, doc, v, w, h, whole(w, h), dpi);
    c
}
fn fnv(c: &Canvas) -> u64 {
    c.px[..(c.w * c.h) as usize].iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
// (a small xorshift: the regions are the same every run)
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as i32
    }
}
// doc without its background
fn no_back(d: &LytDoc) -> LytDoc {
    let mut d = d.clone();
    lyt_set_back(&mut d, None);
    d
}
fn top_band(doc: &LytDoc, dpi: f32) -> i32 {
    let hmm = doc.head("top").and_then(|t| t.parse::<i64>().ok()).filter(|&t| t <= 10_000).unwrap_or(1200);
    lyt_mm_px(hmm, dpi)
}
fn gray_of(p: &LytPrim) -> Option<u8> {
    match *p {
        LytPrim::Line { gray, .. } | LytPrim::Frame { gray, .. } | LytPrim::Fill { gray, .. } | LytPrim::Circle { gray, .. } | LytPrim::Text { gray, .. } => {
            Some(gray)
        }
        LytPrim::Paper { .. } | LytPrim::Back { .. } => None,
    }
}
fn texts(list: &[LytPrim]) -> Vec<(Rect, String, u8, FontFace)> {
    list.iter()
        .filter_map(|p| match p {
            LytPrim::Text { r, text, gray, face, .. } => Some((*r, text.clone(), *gray, *face)),
            _ => None,
        })
        .collect()
}
// The horizontal and vertical rules of a gray: (top or left, from, to), sorted.
fn rules(list: &[LytPrim], gray: u8, horizontal: bool) -> Vec<(i32, i32, i32)> {
    let mut v: Vec<(i32, i32, i32)> = list
        .iter()
        .filter_map(|p| match *p {
            LytPrim::Line { x0, y0, x1, y1, gray: g, dash: 0, .. } if g == gray && (y0 == y1) == horizontal => {
                Some(if horizontal { (y0, x0.min(x1), x0.max(x1)) } else { (x0, y0.min(y1), y0.max(y1)) })
            }
            _ => None,
        })
        .collect();
    v.sort();
    v
}

// The samples are what the fingerprint hashes: every one of them parses and binds (none is dropped).
fn samples_all_parse() {
    check!(lyt_every_drawing().len() == 18);
    for (d, _) in lyt_every_drawing() {
        check!(lyt_check(&d).is_ok() && !lyt_newer(&d));
    }
}

// A drawing is pure in its pixels: every sample drawn whole equals it drawn as 4 x 4 tiles and then 3 regions again
// over them, at the fingerprint's size and at a Nomad's page (227 dpi).
fn purity() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for (i, (d, v)) in lyt_every_drawing().iter().enumerate() {
        for (w, h, dpi) in [(W, H, 300.0), (1404, 1872, 227.0)] {
            if w != W && i % 3 != 0 {
                continue; // (a third of them at the large size: the time)
            }
            let a = render(d, v, w, h, dpi);
            let mut b = canvas(w, h, 7);
            for ty in 0..4 {
                for tx in 0..4 {
                    let r = Rect { x: tx * w / 4, y: ty * h / 4, w: (tx + 1) * w / 4 - tx * w / 4, h: (ty + 1) * h / 4 - ty * h / 4 };
                    lyt_render(&mut b, d, v, w, h, r, dpi);
                }
            }
            for _ in 0..3 {
                let (x, y) = (rng.below(w), rng.below(h));
                let r = Rect { x, y, w: 1 + rng.below(w - x), h: 1 + rng.below(h - y) };
                lyt_render(&mut b, d, v, w, h, r, dpi);
            }
            if a.px != b.px {
                eprintln!("  sample {i} at {w}x{h}: tiles differ");
            }
            check!(a.px == b.px);
            // (and the canvas's clip is the caller's again)
            check!(b.clip == whole(w, h));
        }
    }
}

// The e-ink rules of the list (DESIGN 1.6, amended by #527), for every sample: the grays are the panel's levels, the
// only fills are black (the active tab) and white knockouts listed right after a background (in its run, before
// anything else), every rule, frame and circle is at least 2 px at 300 dpi, nothing is in the top band, and the
// rules, frames and fills are inside the page.
fn primitive_list_rules() {
    let t2 = 2; // thick(2, 300)
    for (i, (d, v)) in lyt_every_drawing().iter().enumerate() {
        for (w, h, dpi) in [(W, H, 300.0), (1860, 2480, 300.0), (1404, 1872, 227.0)] {
            let list = lyt_draw_list(d, v, w, h, dpi);
            check!(!list.is_empty());
            let top = top_band(d, dpi);
            let page = whole(w, h);
            // (the background's run: its pattern and knockouts, up to the first primitive of the layout itself)
            let run = if lyt_back(d).is_some() { lyt_draw_list(d, v, w, h, dpi).len() - lyt_draw_list(&no_back(d), v, w, h, dpi).len() } else { 0 };
            for (k, p) in list.iter().enumerate() {
                let r = lyt_prim_rect(p);
                let ok_gray = gray_of(p).is_none_or(|g| LYT_GRAYS.contains(&g));
                let ok_fill = match p {
                    LytPrim::Fill { gray: 0, .. } => k >= run,
                    LytPrim::Fill { gray: 255, .. } => k < run,
                    LytPrim::Fill { .. } => false,
                    LytPrim::Back { .. } => k < run,
                    _ => true,
                };
                let ok_width = dpi != 300.0
                    || match *p {
                        LytPrim::Line { w, .. } | LytPrim::Frame { w, .. } | LytPrim::Circle { w, .. } => w >= t2,
                        _ => true,
                    };
                let ok_top = rect_is_empty(r) || r.y >= top;
                let ok_inside = !matches!(p, LytPrim::Line { .. } | LytPrim::Frame { .. } | LytPrim::Fill { .. }) || rect_contains_rect(page, r);
                let ok_text = match p {
                    LytPrim::Text { text, face, cap_px, .. } => !text.is_empty() && *cap_px > 0 && matches!(face, FontFace::Fixed | FontFace::FixedBold),
                    _ => true,
                };
                if !(ok_gray && ok_fill && ok_width && ok_top && ok_inside && ok_text) {
                    eprintln!("  sample {i} at {w}x{h}: {p:?}");
                }
                check!(ok_gray && ok_fill && ok_width && ok_top && ok_inside && ok_text);
            }
        }
    }
}

// The pixels: every pixel outside the text, the circles and the embedded papers (anti-aliased by design) is one of
// the panel's levels the layout chose: white, a rule's, a frame's or the active tab's black.
fn pixels_outside_text() {
    for (i, (d, v)) in lyt_every_drawing().iter().enumerate() {
        for (w, h, dpi) in [(W, H, 300.0), (1404, 1872, 227.0)] {
            let c = render(d, v, w, h, dpi);
            let mut skip = vec![false; (w * h) as usize];
            for p in lyt_draw_list(d, v, w, h, dpi) {
                if matches!(p, LytPrim::Text { .. } | LytPrim::Circle { .. } | LytPrim::Paper { .. } | LytPrim::Back { .. }) {
                    let r = rect_intersect(lyt_prim_rect(&p), whole(w, h));
                    for y in r.y..r.y + r.h {
                        skip[(y * w + r.x) as usize..(y * w + r.x + r.w) as usize].fill(true);
                    }
                }
            }
            let bad = (0..(w * h) as usize).filter(|&k| !skip[k] && !LYT_GRAYS.contains(&c.px[k])).count();
            if bad > 0 {
                eprintln!("  sample {i} at {w}x{h}: {bad} pixels off the palette");
            }
            check!(bad == 0);
        }
    }
}

// A page prints the names its layout baked, whatever the language in use: the samples (which bake none: the English
// every layout falls back to) and a layout baked in Spanish draw byte for byte the same under English and Spanish,
// and the Spanish one prints its own names.
fn names_are_baked() {
    let day = "grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3\nn.1.sizes=1200,*1\nn.2=heading\nn.2.text={date}\nn.3=month\n";
    let v = vars("date=2027-01-04\n");
    check!(i18n_set("es"));
    let mut es = parse(day);
    lyt_bake_names(&mut es);
    check!(i18n_set("en"));
    let mut en = parse(day);
    lyt_bake_names(&mut en);
    let samples = lyt_every_drawing();
    let draw_all = || -> Vec<u64> {
        // (each sample drawn between the Spanish layout's two draws: the cache of the last layouts holds none of them)
        let mut out: Vec<u64> = samples.iter().map(|(d, v)| fnv(&render(d, v, W, H, 300.0))).collect();
        out.push(fnv(&render(&es, &v, W, H, 300.0)));
        out
    };
    let under_en = draw_all();
    check!(i18n_set("es"));
    let under_es = draw_all();
    check!(i18n_set("en"));
    check!(under_en == under_es);
    let es_list = lyt_draw_list(&es, &v, W, H, 300.0);
    let en_list = lyt_draw_list(&en, &v, W, H, 300.0);
    check!(es_list != en_list);
    let printed = |l: &[LytPrim]| texts(l).into_iter().map(|t| t.1).collect::<Vec<_>>().join(" ");
    check!(printed(&es_list).contains("enero") && printed(&en_list).contains("January"));
}

// Whole cells: a checklist's rows tile its region (the nearest whole number of rows, the last rule on the bottom
// edge), or with a number of rows asked for start at the top (tiling it when under half a row would be left); a
// ruled paper's lines at its spacing from the top, none within half a line of the bottom edge (review, #493: a rule
// there drew a double line with the divider under it); a graph paper's squares whole, the rest split to both sides.
fn whole_cells() {
    let page = "grimoire-layout 1\nroot=1\ntop=0\nside=0\nbottom=0\nn.1=";
    let v = LytVars::default();
    // checklist, 7 mm rows (83 px) in 800: 9.6 rows, so 10 rows of 80 px, the last rule on the bottom edge
    let d = parse(&format!("{page}checklist\nn.1.pitch=700\n"));
    let list = lyt_draw_list(&d, &v, W, H, 300.0);
    let r = rules(&list, 119, true);
    check!(r.len() == 10);
    check!(r.windows(2).all(|p| p[1].0 - p[0].0 == H / 10));
    check!(r[0].0 + 2 == H / 10 && r[r.len() - 1].0 + 2 == H);
    // every row's box, 3.8 mm, in its row
    let boxes: Vec<Rect> = list.iter().filter_map(|p| if let LytPrim::Frame { r, gray: 68, .. } = p { Some(*r) } else { None }).collect();
    check!(boxes.len() == r.len() && boxes.iter().all(|b| b.w == lyt_mm_px(380, 300.0) && b.h == b.w));
    // three rows of 9 mm asked for: at the top, the rest white under the third
    let d = parse(&format!("{page}checklist\nn.1.rows=3\nn.1.pitch=900\n"));
    let r = rules(&lyt_draw_list(&d, &v, W, H, 300.0), 119, true);
    let pitch = lyt_mm_px(900, 300.0);
    check!(r.len() == 3 && (0..3).all(|k| r[k].0 + 2 == (k as i32 + 1) * pitch));
    // seven rows that just do not fit at 11 mm: shrunk to tile the region, the last rule on its bottom edge
    let d = parse(&format!("{page}checklist\nn.1.rows=7\nn.1.pitch=1100\n"));
    let r = rules(&lyt_draw_list(&d, &v, W, H, 300.0), 119, true);
    check!(r.len() == 7 && r[6].0 + 2 == H);
    // Narrow rule without a margin, filling: lines 65 px apart from a whole line under the top, the last more than
    // half a line above the bottom edge (11 of them in 800 px: a 12th would be 20 px above it)
    let d = parse(&format!("{page}paper\nn.1.kind=5\n"));
    let list = lyt_draw_list(&d, &v, W, H, 300.0);
    let r = rules(&list, 119, true);
    let p = lyt_mm_px(550, 300.0);
    check!(r.len() == 11 && r.windows(2).all(|q| q[1].0 - q[0].0 == p));
    check!((r[0].0 + 1 - p).abs() <= 1 && H - (r[10].0 + 1) >= p / 2);
    check!(rules(&list, 102, false).is_empty());
    // graph paper: 10 whole squares across (11 lines), 5 px over on each side
    let d = parse(&format!("{page}paper\nn.1.kind=11\n"));
    let list = lyt_draw_list(&d, &v, W, H, 300.0);
    let mut xs: Vec<i32> = list
        .iter()
        .filter_map(|p| match *p {
            LytPrim::Line { x0, y0, y1, .. } if y0 != y1 => Some(x0),
            _ => None,
        })
        .collect();
    xs.sort();
    let s = lyt_mm_px(500, 300.0);
    check!(xs.len() == (W / s + 1) as usize && xs.windows(2).all(|q| q[1] - q[0] == s));
    let (left, right) = (xs[0] + 1, W - (xs[xs.len() - 1] + 1));
    check!((left - right).abs() <= 1);
    // every fifth darker
    check!(list.iter().filter(|p| matches!(p, LytPrim::Line { gray: 85, .. })).count() > 0);
}

// A schedule's rows are never under 5 mm: 7 to 21 every 30 minutes in 40 mm falls back to hourly rows (and, 2.9 mm
// an hour, labels every other hour); in 160 mm it keeps its half hours, dashed.
fn schedule_falls_back() {
    let page = "grimoire-layout 1\nroot=1\ntop=0\nside=0\nbottom=0\nn.1=schedule\nn.1.from=7\nn.1.to=21\nn.1.step=30\n";
    let d = parse(page);
    let v = LytVars::default();
    let h = lyt_mm_px(4000, 300.0);
    let list = lyt_draw_list(&d, &v, W, h, 300.0);
    let dashed = list.iter().filter(|p| matches!(p, LytPrim::Line { dash, .. } if *dash != 0)).count();
    check!(dashed == 0);
    check!(rules(&list, 119, true).len() == 15);
    let labels: Vec<String> = texts(&list).into_iter().map(|t| t.1).collect();
    check!(labels == ["7", "9", "11", "13", "15", "17", "19"]);
    // 160 mm: 28 rows of 5.6 mm, a dashed line at each half hour, every hour labelled
    let h = lyt_mm_px(16_000, 300.0);
    let list = lyt_draw_list(&d, &v, W, h, 300.0);
    check!(list.iter().filter(|p| matches!(p, LytPrim::Line { dash, gray: 136, .. } if *dash == 2)).count() == 14);
    check!(texts(&list).len() == 14);
    // the 12-hour clock
    let d = parse(&format!("{page}n.1.clock=12\n"));
    let labels: Vec<String> = texts(&lyt_draw_list(&d, &v, W, h, 300.0)).into_iter().map(|t| t.1).collect();
    check!(labels.first().map(String::as_str) == Some("7a") && labels.contains(&"12p".to_string()) && labels.contains(&"1p".to_string()));
}

// A month's grid: the column of its first day by the week's first day, and as many rows as weeks it touches.
fn month_grid() {
    let page = |ws: &str| format!("grimoire-layout 1\nroot=1\ntop=0\nside=0\nbottom=0\n{ws}n.1=month\nn.1.title=0\nn.1.weeknum=0\n");
    // (column of day 1, rows, first weekday's letter)
    let grid = |d: &LytDoc, date: &str| -> (i32, usize, String) {
        let list = lyt_draw_list(d, &vars(&format!("date={date}\n")), 700, 700, 300.0);
        let cols = rules(&list, 119, false);
        let rows = rules(&list, 119, true);
        let (x0, cw) = (cols[0].0, (cols[7].0 - cols[0].0) / 7);
        let t = texts(&list);
        let one = t.iter().find(|t| t.1 == "1").map_or(-1, |t| (t.0.x - x0) / cw);
        (one, rows.len() - 1, t[0].1.clone())
    };
    let monday = parse(&page(""));
    let sunday = parse(&page("weekstart=6\n"));
    // 1 January 2027 is a Friday
    check!(grid(&monday, "2027-01-20") == (4, 5, "M".to_string()));
    check!(grid(&sunday, "2027-01-20") == (5, 6, "S".to_string()));
    // February 2027 begins on a Monday (4 rows from Monday); February 2026 on a Sunday (4 rows from Sunday, 5 from
    // Monday)
    check!(grid(&monday, "2027-02-10").1 == 4);
    check!(grid(&sunday, "2026-02-10").1 == 4 && grid(&monday, "2026-02-10").1 == 5);
    // the weekend's numbers bold, the others not; an undated month an empty grid of 6 rows
    let list = lyt_draw_list(&monday, &vars("date=2027-01-20\n"), 700, 700, 300.0);
    let t = texts(&list);
    check!(t.iter().any(|t| t.1 == "2" && t.3 == FontFace::FixedBold && t.2 == 51) && t.iter().any(|t| t.1 == "4" && t.3 == FontFace::Fixed && t.2 == 85));
    let undated = lyt_draw_list(&monday, &LytVars::default(), 700, 700, 300.0);
    check!(rules(&undated, 119, true).len() == 7 && texts(&undated).iter().all(|t| t.1.chars().all(|c| c.is_alphabetic())));
    // its day cells link to their pages, its week numbers to their weeks
    let d = parse("grimoire-layout 1\nroot=1\ntop=0\nside=0\nbottom=0\nn.1=month\n");
    let links = lyt_links(&d, &vars("date=2027-01-20\n"), 700, 700, 300.0);
    check!(links.iter().filter(|l| l.target.starts_with("day:2027-01-")).count() == 31);
    check!(links.iter().filter(|l| l.target.starts_with("week:")).count() == 5);
    check!(links.iter().any(|l| l.target == "month:2027-01"));
}

const PLANNER: &str = "grimoire-layout 1\nroot=1\nn.1=across\nn.1.kids=2,3\nn.1.sizes=*1,1200\nn.2=paper\nn.2.kind=10\nn.3=tabs\n";

// Tabs: the page's month black with white text, the others framed; they tile the column with no gap; shorter, their
// short labels; shorter still, no index and year tabs.
fn tabs_tile() {
    let d = parse(PLANNER);
    let v = vars("date=2027-03-10\nunit=month\nstart=2027-01\nmonths=12\n");
    let (w, h, dpi) = (1404, 1872, 227.0);
    let list = lyt_draw_list(&d, &v, w, h, dpi);
    let fills: Vec<Rect> = list.iter().filter_map(|p| if let LytPrim::Fill { r, .. } = p { Some(*r) } else { None }).collect();
    check!(fills.len() == 1);
    let links = lyt_links(&d, &v, w, h, dpi);
    let tabs: Vec<&LytLink> = links.iter().filter(|l| l.rect.x > w / 2).collect();
    let want: Vec<String> = ["index".to_string(), "year:2027".to_string()].into_iter().chain((1..=12).map(|m| format!("month:2027-{m:02}"))).collect();
    check!(tabs.iter().map(|l| l.target.clone()).collect::<Vec<_>>() == want);
    check!(fills.first() == tabs.iter().find(|l| l.target == "month:2027-03").map(|l| &l.rect));
    let white: Vec<_> = texts(&list).into_iter().filter(|t| t.2 == 255).collect();
    check!(white.len() == 1 && white[0].1 == "Mar" && white[0].3 == FontFace::FixedBold && rect_contains_rect(fills[0], white[0].0));
    // the 13 others framed in 119 with 85 text
    check!(list.iter().filter(|p| matches!(p, LytPrim::Frame { gray: 119, .. })).count() == 13);
    // the tabs tile the column: one width, each from where the one before ends, top to bottom of the page rect
    let g = lyt_solve(&d, &v, w, h, dpi);
    let col = g.boxes.iter().find(|b| b.node == 3).map(|b| b.content).unwrap_or_default();
    check!(tabs.iter().all(|l| l.rect.x == col.x && l.rect.w == col.w));
    check!(tabs.windows(2).all(|p| p[1].rect.y == p[0].rect.y + p[0].rect.h));
    check!(tabs[0].rect.y == col.y && tabs[tabs.len() - 1].rect.y + tabs[tabs.len() - 1].rect.h == col.y + col.h);
    // 900 px tall: 7.2 mm a tab, short labels (the months' numbers, the year's last two digits)
    let t = |h: i32| {
        let page = "grimoire-layout 1\nroot=1\ntop=0\nbottom=0\nn.1=across\nn.1.kids=2,3\nn.1.sizes=*1,1200\nn.2=blank\nn.3=tabs\n";
        let d = parse(page);
        (texts(&lyt_draw_list(&d, &v, w, h, dpi)).into_iter().map(|t| t.1).collect::<Vec<_>>(), lyt_links(&d, &v, w, h, dpi).len())
    };
    let (labels, n) = t(900);
    check!(n == 14 && labels.contains(&"27".to_string()) && labels.contains(&"3".to_string()) && !labels.contains(&"Mar".to_string()));
    // 800 px: 6.4 mm, the index and year tabs dropped
    let (labels, n) = t(800);
    check!(n == 12 && !labels.contains(&"27".to_string()));
    // the page's own tabs (path): year, month, week, the active one by the page's unit
    let d = parse("grimoire-layout 1\nroot=1\nn.1=tabs\nn.1.items=path\n");
    let links = lyt_links(&d, &vars("date=2027-03-10\nunit=week\n"), 1404, 300, dpi);
    check!(links.iter().map(|l| l.target.as_str()).collect::<Vec<_>>() == ["year:2027", "month:2027-03", "week:2027-03-08"]);
}

// Link slots: inside the page, none over another, each target well formed, in reading order; a day's arrows and
// heading; a week's day cells; a planner-like page's 14 tabs for a 12-month span.
fn links() {
    for (i, (d, v)) in lyt_every_drawing().iter().enumerate() {
        for (w, h, dpi) in [(W, H, 300.0), (1404, 1872, 227.0)] {
            let l = lyt_links(d, v, w, h, dpi);
            let ok_in = l.iter().all(|k| !rect_is_empty(k.rect) && rect_contains_rect(whole(w, h), k.rect));
            let ok_apart = (0..l.len()).all(|a| (a + 1..l.len()).all(|b| !rect_overlaps(l[a].rect, l[b].rect)));
            let ok_target = l.iter().all(|k| lyt_target_ok(&k.target));
            if !(ok_in && ok_apart && ok_target) {
                eprintln!("  sample {i} at {w}x{h}: {l:?}");
            }
            check!(ok_in && ok_apart && ok_target);
        }
    }
    for t in ["index", "notes", "year:2027", "month:2027-03", "week:2027-03-08", "day:2027-02-28"] {
        check!(lyt_target_ok(t));
    }
    for t in ["", "Index", "year:27", "month:2027-13", "day:2027-02-29", "week:2027-3-8", "notes:1", "page:3"] {
        check!(!lyt_target_ok(t));
    }
    let s = lyt_every_drawing();
    // a day: '<' to the day before, the heading to its week, '>' to the day after
    let l = lyt_links(&s[0].0, &s[0].1, W, H, 300.0);
    check!(l.iter().take(3).map(|k| k.target.as_str()).collect::<Vec<_>>() == ["day:2027-01-03", "week:2027-01-04", "day:2027-01-05"]);
    // a week from Sunday: its 7 days in order, then the tabs (the year's and 12 months'; 1404 x 1872, room for
    // them all)
    let l = lyt_links(&s[1].0, &s[1].1, 1404, 1872, 227.0);
    let days: Vec<String> = (7..=13).map(|d| format!("day:2027-03-{d:02}")).collect();
    if l.len() != 20 {
        eprintln!("  {l:?}");
    }
    check!(l.len() == 20 && l[..7].iter().map(|k| k.target.clone()).collect::<Vec<_>>() == days && l[7].target == "year:2027");
    // (at 600 x 800 the tabs are under 7 mm: the year's dropped, the months' alone)
    let l = lyt_links(&s[1].0, &s[1].1, W, H, 300.0);
    check!(l.len() == 19 && l[7].target == "month:2027-01");
    // mirrored: the tabs on the left
    check!(l[7..].iter().all(|k| k.rect.x < W / 2) && l[..7].iter().all(|k| k.rect.x > W / 10));
    // a planner-like page: 14 tab targets
    let d = parse(PLANNER);
    let v = vars("date=2027-06-01\nunit=day\nstart=2027-01\nmonths=12\n");
    check!(lyt_links(&d, &v, 1404, 1872, 227.0).len() == 14);
    // an index's bound rows link where their target is well formed
    let l = lyt_links(&s[3].0, &s[3].1, W, H, 300.0);
    check!(l.iter().any(|k| k.target == "year:2027") && l.iter().any(|k| k.target == "month:2027-01") && !l.iter().any(|k| k.target == "nowhere"));
    // undated: no dated slot
    check!(lyt_links(&s[5].0, &s[5].1, W, H, 300.0).is_empty());
}

// The cost guard: 62 x 62 cells of month calendars is refused (white, no list, no slots), and the cost is an upper
// bound of what each sample's list holds.
fn cost_refusal() {
    let nest = "grimoire-layout 1\nroot=1\nn.1=repeat\nn.1.count=62\nn.1.cols=8\nn.1.kids=2\nn.2=repeat\nn.2.count=62\nn.2.cols=8\nn.2.kids=3\nn.3=month\n";
    let d = parse(nest);
    let v = vars("date=2027-01-01\n");
    let (w, h) = (1860, 2480);
    let cost = lyt_cost(&d, &v, w, h, 300.0);
    check!(cost.segments > LYT_COST_MAX.segments || cost.dots > LYT_COST_MAX.dots || cost.glyphs > LYT_COST_MAX.glyphs);
    let mut c = canvas(w, h, 0);
    check!(!lyt_render(&mut c, &d, &v, w, h, whole(w, h), 300.0));
    check!(c.px.iter().all(|&p| p == 255));
    check!(lyt_draw_list(&d, &v, w, h, 300.0).is_empty() && lyt_links(&d, &v, w, h, 300.0).is_empty());
    let mut out = canvas(w / 9, h / 9, 0);
    check!(!lyt_preview(&d, &v, w, h, 300.0, &mut out));
    for (d, v) in lyt_every_drawing() {
        let c = lyt_cost(&d, &v, W, H, 300.0);
        let (mut seg, mut dots, mut glyphs) = (0u32, 0u32, 0u32);
        for p in lyt_draw_list(&d, &v, W, H, 300.0) {
            match p {
                LytPrim::Line { .. } | LytPrim::Fill { .. } => seg += 1,
                LytPrim::Frame { .. } => seg += 4,
                LytPrim::Circle { .. } => dots += 1,
                LytPrim::Text { text, .. } => glyphs += text.chars().count() as u32,
                LytPrim::Paper { .. } | LytPrim::Back { .. } => {}
            }
        }
        check!(c.segments >= seg && c.dots >= dots && c.glyphs >= glyphs);
        check!(c.segments <= LYT_COST_MAX.segments && c.dots <= LYT_COST_MAX.dots && c.glyphs <= LYT_COST_MAX.glyphs);
    }
}

// What a newer version made draws white; a word this build lacks draws its `else` block, else its frame and
// caption alone.
fn newer_and_unknown() {
    let d = parse("grimoire-layout 1\nneed=holograms\nroot=1\nn.1=paper\nn.1.kind=11\n");
    let v = LytVars::default();
    let mut c = canvas(W, H, 0);
    check!(!lyt_render(&mut c, &d, &v, W, H, whole(W, H), 300.0) && c.px.iter().all(|&p| p == 255));
    check!(lyt_draw_list(&d, &v, W, H, 300.0).is_empty());
    let known = parse("grimoire-layout 1\nroot=1\nn.1=paper\nn.1.kind=11\n");
    let sticker = parse("grimoire-layout 1\nroot=1\nn.1=sticker\nn.1.else=paper\nn.1.kind=11\n");
    let a = lyt_draw_list(&known, &v, W, H, 300.0);
    check!(!a.is_empty() && a == lyt_draw_list(&sticker, &v, W, H, 300.0));
    check!(render(&known, &v, W, H, 300.0).px == render(&sticker, &v, W, H, 300.0).px);
    let widget = parse("grimoire-layout 1\nroot=1\nn.1=widget\nn.1.frame=thin\nn.1.caption=Later\n");
    let l = lyt_draw_list(&widget, &v, W, H, 300.0);
    check!(l.len() == 2 && matches!(l[0], LytPrim::Frame { gray: 119, .. }) && matches!(&l[1], LytPrim::Text { text, gray: 85, .. } if text == "Later"));
    check!(lyt_links(&widget, &v, W, H, 300.0).is_empty());
}

// A preview at a ninth of a page's size is a miniature at its own density: lines still drawn, the whole drawn.
fn preview_has_lines() {
    let s = lyt_every_drawing();
    let (w, h) = (1860, 2480);
    for k in [0usize, 2, 6] {
        let mut out = canvas(w / 9, h / 9, 7);
        check!(lyt_preview(&s[k].0, &s[k].1, w, h, 300.0, &mut out));
        let dark = out.px.iter().filter(|&&p| p <= 136).count();
        let white = out.px.iter().filter(|&&p| p == 255).count();
        check!(dark > 200 && white > out.px.len() / 3 && !out.px.contains(&7));
    }
}

// The fingerprint: 0 stays 0, nothing else becomes 0, every sample's pixels are in it (a sample drawn otherwise
// moves it), and the renderer's takes it in.
fn fingerprint() {
    check!(lyt_fingerprint(0) == 0);
    let s = lyt_every_drawing();
    let a = lyt_fingerprint_with(0x1234_5678_9abc_def0, &s);
    check!(a != 0 && a == lyt_fingerprint(0x1234_5678_9abc_def0));
    check!(lyt_fingerprint_with(1, &s) != 0 && lyt_fingerprint_with(u64::MAX, &s) != 0 && lyt_fingerprint_with(1, &s) != lyt_fingerprint_with(2, &s));
    let mut t = s.clone();
    if let Some(n) = t[0].0.node_mut(2) {
        n.set_param("size", "s");
    }
    check!(lyt_fingerprint_with(0x1234_5678_9abc_def0, &t) != a);
    let mut t = s.clone();
    t[2].1.set("date", "2026-03-15");
    check!(lyt_fingerprint_with(0x1234_5678_9abc_def0, &t) != a);
    let ink = page_ink_fingerprint();
    check!(page_render_fingerprint() == page_render_fingerprint_with(ink, &paper_render));
}

// Every block word and every choice of every block, region, split and repeat is drawn by some sample, dated and
// undated, mirrored, cramped, with a word this build lacks.
fn samples_cover_every_choice() {
    let s = lyt_every_drawing();
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for (d, _) in &s {
        for n in &d.nodes {
            let word = if n.is_container() { n.word.clone() } else { lyt_block_of(n).map_or(String::new(), |b| b.word.to_string()) };
            let keys: Vec<&LytParamDef> = match lyt_block(&word) {
                Some(b) => b.params.iter().collect(),
                None if n.is_repeat() => lyt_repeat_params().iter().collect(),
                None if n.is_container() => lyt_split_params().iter().collect(),
                None => Vec::new(),
            };
            for p in keys.into_iter().chain(lyt_node_params()) {
                seen.push((word.clone(), p.key.to_string(), lyt_param(d, n.id, p.key).to_string()));
            }
            seen.push((word, String::new(), String::new()));
        }
    }
    let has = |w: &str, k: &str, v: &str| seen.iter().any(|(a, b, c)| a == w && b == k && c == v);
    for b in lyt_blocks() {
        if !has(b.word, "", "") {
            eprintln!("  no sample draws {}", b.word);
        }
        check!(has(b.word, "", ""));
        for p in b.params {
            let values: Vec<&str> = match p.ty {
                LytParamType::Choice(list) => list.iter().map(|c| c.0).collect(),
                LytParamType::Switch => vec!["0", "1"],
                _ => Vec::new(),
            };
            for val in values {
                if !has(b.word, p.key, val) {
                    eprintln!("  no sample draws {} {}={}", b.word, p.key, val);
                }
                check!(has(b.word, p.key, val));
            }
        }
    }
    for (word, defs) in [("repeat", lyt_repeat_params()), ("down", lyt_split_params()), ("across", lyt_split_params())] {
        for p in defs.iter().chain(lyt_node_params()) {
            if let LytParamType::Choice(list) = p.ty {
                for (val, _) in list {
                    if !has(word, p.key, val) {
                        eprintln!("  no sample draws {word} {}={val}", p.key);
                    }
                    check!(has(word, p.key, val));
                }
            }
        }
    }
    let dated = s.iter().filter(|(_, v)| v.date().is_some()).count();
    check!(dated > 0 && dated < s.len());
    check!(s.iter().any(|(d, _)| d.head("mirror") == Some("1") && d.head("weekstart") == Some("6")));
    check!(s.iter().any(|(d, v)| !lyt_solve(d, v, W, H, 300.0).cramped.is_empty()));
    check!(s.iter().any(|(d, _)| d.nodes.iter().any(|n| lyt_block(&n.word).is_none() && !n.is_container() && lyt_block_of(n).is_some())));
    check!(s.iter().any(|(d, _)| d.nodes.iter().any(|n| lyt_block(&n.word).is_none() && !n.is_container() && lyt_block_of(n).is_none())));
    check!(s.iter().any(|(d, _)| d.nodes.iter().any(|n| n.word == "paper" && n.param("kind").and_then(|k| k.parse::<u32>().ok()).is_some_and(|k| paper_is_custom(PaperKind(k))))));
}

// ---- a page's background, the centered page's frames, the tabs' words and slots (#527) ----

// "Centered on dots" as its preset writes it: dots behind a center of plain paper in a thin frame, 80% both ways.
const CENTERED: &str = "grimoire-layout 1\nback=10\nroot=1\nside=0\nbottom=0\nn.1=down\nn.1.kids=2,3,4\nn.1.sizes=*1,*8,*1\n\
n.2=blank\nn.4=blank\nn.3=across\nn.3.kids=5,6,7\nn.3.sizes=*1,*8,*1\nn.5=blank\nn.7=blank\n\
n.6=paper\nn.6.kind=4\nn.6.role=center\nn.6.frame=thin\n";

// the knockouts of a list: its white fills
fn knockouts(list: &[LytPrim]) -> Vec<Rect> {
    list.iter().filter_map(|p| if let LytPrim::Fill { r, gray: 255 } = p { Some(*r) } else { None }).collect()
}

// A background is the paper as a page of its own, page-wide in phase: outside the knockouts the centered page equals
// paper_render of Dot grid pixel for pixel (Normal, its own spacing), so the dots of the left and right margins sit
// on the same columns; the center (its box and `clear` around) is white but for its frame; no background (none,
// Blank, a paper no background takes, a word this build lacks) leaves the list exactly as it is without the key.
fn background_page_wide() {
    let d = parse(CENTERED);
    let v = LytVars::default();
    for (w, h, dpi) in [(1404, 1872, 227.0), (1860, 2480, 300.0)] {
        let c = render(&d, &v, w, h, dpi);
        let mut want = canvas(w, h, 255);
        paper_render(&mut want, PAPER_DOTS, whole(w, h), dpi);
        let list = lyt_draw_list(&d, &v, w, h, dpi);
        let ko = knockouts(&list);
        check!(!ko.is_empty() && matches!(list[0], LytPrim::Back { kind: PAPER_DOTS, .. }));
        // (inside the solved page: the top band above it is the device's, white)
        let a = lyt_solve(&d, &v, w, h, dpi).page;
        let mut bad = 0;
        for y in a.y..a.y + a.h {
            for x in a.x..a.x + a.w {
                if !ko.iter().any(|r| rect_contains(*r, x, y)) && c.px[(y * w + x) as usize] != want.px[(y * w + x) as usize] {
                    bad += 1;
                }
            }
        }
        if bad > 0 {
            eprintln!("  {w}x{h}: {bad} pixels unlike the Dot grid page");
        }
        check!(bad == 0);
        // (and some dots in each margin)
        let g = lyt_solve(&d, &v, w, h, dpi);
        let f = lyt_frame_of(&d).expect("centered");
        for m in [f.top, f.bottom, f.left, f.right] {
            let r = g.boxes.iter().find(|b| b.node == m).map(|b| b.rect).unwrap_or_default();
            let dark = (r.y..r.y + r.h).flat_map(|y| (r.x..r.x + r.w).map(move |x| (x, y))).filter(|&(x, y)| c.px[(y * w + x) as usize] < 200).count();
            check!(dark > 0);
        }
    }
    let plain = no_back(&d);
    let a = lyt_draw_list(&plain, &v, W, H, 300.0);
    check!(knockouts(&a).is_empty() && !a.iter().any(|p| matches!(p, LytPrim::Back { .. })));
    for none in ["4", "1", "2", "12", "99", "sparkles", ""] {
        let mut t = plain.clone();
        t.set_head("back", none);
        check!(lyt_back(&t).is_none() && lyt_draw_list(&t, &v, W, H, 300.0) == a);
    }
}

// The knockouts: no pattern pixel within `clear` of a region that is not a Background region (a checklist, a heading)
// or of a framed container, a Background region's caption strip is white, and a plain split's gap shows the pattern.
fn background_knockouts() {
    let v = vars("date=2027-04-12\n");
    let text = "grimoire-layout 1\nback=11\nback.clear=300\nroot=1\nn.1=down\nn.1.kids=2,3,4\nn.1.gap=900\n\
n.2=heading\nn.3=across\nn.3.kids=5,6\nn.3.frame=thin\nn.5=checklist\nn.6=blank\nn.4=blank\nn.4.caption=Notes\n";
    let d = parse(text);
    let (w, h, dpi) = (1404, 1872, 227.0);
    let with = render(&d, &v, w, h, dpi);
    let without = render(&no_back(&d), &v, w, h, dpi);
    let g = lyt_solve(&d, &v, w, h, dpi);
    let clear = lyt_mm_px(300, dpi);
    let page = g.page;
    let boxr = |id: u16| g.boxes.iter().find(|b| b.node == id).copied().expect("box");
    // (the heading and the framed across, `clear` around; the caption strip of the Background region)
    let n4 = boxr(4);
    let strip = Rect { x: n4.rect.x, y: n4.rect.y, w: n4.rect.w, h: n4.content.y - n4.rect.y };
    check!(strip.h > 0);
    for r in [rect_intersect(rect_inflate(boxr(2).rect, clear), page), rect_intersect(rect_inflate(boxr(3).rect, clear), page), strip] {
        let differ = (r.y..r.y + r.h).flat_map(|y| (r.x..r.x + r.w).map(move |x| (y * w + x) as usize)).filter(|&k| with.px[k] != without.px[k]).count();
        if differ > 0 {
            eprintln!("  {differ} pattern pixels in {r:?}");
        }
        check!(differ == 0);
    }
    // the Background region below its strip, and the plain split's gaps, show the pattern
    let below = Rect { x: n4.content.x, y: n4.content.y, w: n4.content.w, h: n4.content.h };
    let shows = |r: Rect| (r.y..r.y + r.h).flat_map(|y| (r.x..r.x + r.w).map(move |x| (y * w + x) as usize)).any(|k| with.px[k] != without.px[k]);
    check!(shows(below));
    let (b2, b3) = (boxr(2).rect, boxr(3).rect);
    check!(b3.y - (b2.y + b2.h) > 2 * clear);
    // (outside the clear of both: the gap's middle)
    let mid = (b2.y + b2.h + b3.y) / 2;
    check!(shows(Rect { x: page.x, y: mid - 2, w: page.w, h: 4 }));
}

// Every pattern and every weight draws: each of LYT_BACK_PAPERS and LYT_MOTIFS at light, normal and strong behind the
// centered page is on the panel's grays (its circles and papers aside), page-wide (some pixels in each margin), and
// unlike no background; a weight differs from normal where the pattern takes one (not isometric, hexagon, staves), a
// spacing of its own differs too. The samples draw each motif, a background as a paper (`Back`), one as rulings, and
// each weight.
fn samples_cover_every_background() {
    let base = parse(CENTERED);
    let v = LytVars::default();
    let (w, h, dpi) = (702, 936, 113.5);
    let plain = render(&no_back(&base), &v, w, h, dpi);
    let mut patterns: Vec<LytPattern> = LYT_BACK_PAPERS.iter().map(|&k| LytPattern::Paper(k)).collect();
    patterns.extend(LYT_MOTIFS.iter().map(|&(m, _)| LytPattern::Motif(m)));
    check!(patterns.len() == 13);
    for p in patterns {
        let mut got: Vec<u64> = Vec::new();
        for weight in 0..3u8 {
            let mut d = base.clone();
            lyt_set_back(&mut d, Some(LytBack { pattern: p, pitch: 0, weight, clear: LYT_BACK_CLEAR }));
            check!(lyt_back(&d).map(|b| b.pattern) == Some(p));
            let c = render(&d, &v, w, h, dpi);
            check!(c.px != plain.px);
            let list = lyt_draw_list(&d, &v, w, h, dpi);
            check!(list.iter().all(|q| gray_of(q).is_none_or(|g| LYT_GRAYS.contains(&g))));
            got.push(fnv(&c));
        }
        let weighs = lyt_back_pitch_range(p).is_some();
        if weighs != (got[0] != got[1] && got[1] != got[2]) {
            eprintln!("  {p:?}: weights {got:x?}");
        }
        check!(weighs == (got[0] != got[1] && got[1] != got[2]));
        if let Some((lo, _)) = lyt_back_pitch_range(p) {
            let mut d = base.clone();
            lyt_set_back(&mut d, Some(LytBack { pattern: p, pitch: lo, weight: 1, clear: LYT_BACK_CLEAR }));
            check!(fnv(&render(&d, &v, w, h, dpi)) != got[1]);
        }
    }
    let s = lyt_every_drawing();
    let backs: Vec<LytBack> = s.iter().filter_map(|(d, _)| lyt_back(d)).collect();
    for (m, _) in LYT_MOTIFS {
        check!(backs.iter().any(|b| b.pattern == LytPattern::Motif(m)));
    }
    for wt in 0..3u8 {
        check!(backs.iter().any(|b| b.weight == wt));
    }
    let lists: Vec<Vec<LytPrim>> = s.iter().filter(|(d, _)| lyt_back(d).is_some()).map(|(d, v)| lyt_draw_list(d, v, W, H, 300.0)).collect();
    check!(lists.iter().any(|l| matches!(l.first(), Some(LytPrim::Back { .. }))));
    check!(lists.iter().any(|l| matches!(l.first(), Some(LytPrim::Circle { .. }))));
    check!(lists.iter().any(|l| matches!(l.first(), Some(LytPrim::Line { .. }))));
}

// The frame styles as the design draws them: double two black outlines 1.2 mm apart, dashed four gray dashed lines,
// corners eight black arms of min(6 mm, a quarter of the side), ornate those and four rings; each keeps its content
// clear of it by lyt_frame_inset.
fn frame_styles() {
    let v = LytVars::default();
    let dpi = 300.0;
    // (thick(2) and thick(3) at 300 dpi: the thin and the corners insets)
    let t2 = lyt_frame_inset("thin", dpi);
    let t3 = lyt_frame_inset("corners", dpi);
    for style in ["double", "dashed", "corners", "ornate"] {
        let d = parse(&format!("grimoire-layout 1\nroot=1\nn.1=blank\nn.1.frame={style}\n"));
        let list = lyt_draw_list(&d, &v, W, H, dpi);
        let g = lyt_solve(&d, &v, W, H, dpi);
        let b = g.boxes[0];
        let inset = lyt_frame_inset(style, dpi);
        check!(inset > 0 && b.content == Rect { x: b.rect.x + inset, y: b.rect.y + inset, w: b.rect.w - 2 * inset, h: b.rect.h - 2 * inset });
        match style {
            "double" => {
                let f: Vec<(Rect, i32, u8)> = list.iter().filter_map(|p| if let LytPrim::Frame { r, w, gray } = p { Some((*r, *w, *gray)) } else { None }).collect();
                check!(f.len() == 2 && f.iter().all(|&(_, w, g)| w == t2 && g == 0));
                check!(f[1].0.x - f[0].0.x == t2 + lyt_mm_px(120, dpi) && f[0].0 == b.rect);
            }
            "dashed" => {
                check!(list.len() == 4 && list.iter().all(|p| matches!(p, LytPrim::Line { w, gray: 119, dash, .. } if *w == t2 && *dash > 0)));
            }
            _ => {
                let lines: Vec<&LytPrim> = list.iter().filter(|p| matches!(p, LytPrim::Line { .. })).collect();
                let rings = list.iter().filter(|p| matches!(p, LytPrim::Circle { gray: 0, .. })).count();
                check!(lines.len() == 8 && lines.iter().all(|p| matches!(p, LytPrim::Line { w, gray: 0, dash: 0, .. } if *w == t3)));
                check!(rings == if style == "ornate" { 4 } else { 0 });
                let arm = lyt_mm_px(600, dpi).min(b.rect.w / 4);
                check!(lines.iter().any(|p| matches!(p, LytPrim::Line { x0, x1, y0, y1, .. } if y0 == y1 && x1 - x0 == arm)));
                // (the rings, in the corners, clear the content: from a ring's centre to the content's nearest point is
                // more than its radius and its line)
                let k = b.content;
                for p in &list {
                    if let LytPrim::Circle { cx, cy, r, w, .. } = p {
                        let (nx, ny) = ((*cx).clamp(k.x, k.x + k.w - 1), (*cy).clamp(k.y, k.y + k.h - 1));
                        let far = (((nx - cx) * (nx - cx) + (ny - cy) * (ny - cy)) as f64).sqrt();
                        check!(far > (*r + *w) as f64);
                    }
                }
            }
        }
    }
}

// The cost guard counts the background: its pattern (a paper's cost over the page, as an embedded paper's) and one
// segment a knockout, added to the layout's own; a page the layout alone draws is refused with a background that takes
// it past the cap (white, no list, no slots): Daily on a hexagon background on a page of 47 x 63 cm (1860 x 2480 at 100
// dpi: about 22,000 segments of hexagons).
fn background_cost() {
    let v = vars("date=2027-01-04\n");
    let (w, h) = (1860, 2480);
    let d = parse(DAILY);
    let mut hex = d.clone();
    hex.set_head("back", "19");
    for dpi in [300.0, 100.0] {
        let (a, b) = (lyt_cost(&d, &v, w, h, dpi), lyt_cost(&hex, &v, w, h, dpi));
        let ko = knockouts(&lyt_draw_list(&hex, &v, w, h, 300.0)).len() as u32;
        check!(b.segments > a.segments && b.dots == a.dots && b.glyphs == a.glyphs);
        if dpi == 300.0 {
            check!(ko > 0 && b.segments >= a.segments + ko);
        }
        check!(a.segments <= LYT_COST_MAX.segments && a.dots <= LYT_COST_MAX.dots && a.glyphs <= LYT_COST_MAX.glyphs);
        check!((b.segments > LYT_COST_MAX.segments) == (dpi == 100.0));
    }
    check!(!lyt_draw_list(&d, &v, w, h, 100.0).is_empty() && lyt_draw_list(&hex, &v, w, h, 100.0).is_empty());
    check!(lyt_slots(&hex, &v, w, h, 100.0).is_empty() && lyt_links(&hex, &v, w, h, 100.0).is_empty());
    let mut c = canvas(w, h, 0);
    check!(!lyt_render(&mut c, &hex, &v, w, h, whole(w, h), 100.0) && c.px.iter().all(|&p| p == 255));
}

// The tabs' own words (index.text, year.text): a word in the node's place of the head's, a token filled in from the
// page's date, and every tab a slot (lyt_slots) with its target and label, the Index tab's "index" whatever its word.
fn tab_words_and_slots() {
    let base = "grimoire-layout 1\nroot=1\nn.1=across\nn.1.kids=2,3\nn.1.sizes=*1,1200\nn.2=blank\nn.3=tabs\n";
    let v = LytVars::default();
    // (a page's size where the Index and Year tabs fit beside the twelve months; the first two tabs' labels)
    let (pw, ph) = (1860, 2480);
    let labels = |d: &LytDoc, v: &LytVars| -> Vec<String> { lyt_slots(d, v, pw, ph, 300.0).into_iter().take(2).map(|s| s.label).collect() };
    let d = parse(base);
    check!(labels(&d, &v) == ["Index", "Year"]);
    let sl = lyt_slots(&d, &v, pw, ph, 300.0);
    check!(sl.len() == 14 && sl[0].target == "index" && sl[1].target.is_empty() && sl[2].label == "Jan" && sl[2].target.is_empty());
    check!(!rect_overlaps(sl[0].rect, sl[1].rect));
    let d = parse(&format!("{base}n.3.index.text=Contents\nn.3.year.text=Plans\n"));
    check!(labels(&d, &v) == ["Contents", "Plans"]);
    check!(lyt_tab_word(&d, 3, "index") == "Contents" && lyt_tab_word(&d, 3, "year") == "Plans");
    // (a head's baked word under the node's own)
    let d = parse(&format!("{base}names.index=Índice\n"));
    check!(labels(&d, &v) == ["Índice", "Year"] && lyt_tab_word(&d, 3, "index") == "Índice");
    // (a date: the year's number, or the word with its tokens filled in; the Year tab then goes to the year)
    let dated = vars("date=2027-04-12\n");
    let d = parse(base);
    check!(labels(&d, &dated) == ["Index", "2027"]);
    let d = parse(&format!("{base}n.3.year.text=Year {{year}}\n"));
    check!(labels(&d, &dated) == ["Index", "Year 2027"] && labels(&d, &v) == ["Index", "Year"]);
    check!(lyt_slots(&d, &dated, pw, ph, 300.0)[1].target == "year:2027");
    // (hidden: the switch, as before)
    let d = parse(&format!("{base}n.3.index=0\n"));
    check!(labels(&d, &v) == ["Year", "Jan"]);
    // (the drawing prints the word: a row of tabs across the top of the page)
    let d = parse("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3\nn.1.sizes=1200,*1\nn.2=tabs\nn.2.index.text=Plan\nn.3=blank\n");
    let drawn = texts(&lyt_draw_list(&d, &v, pw, ph, 300.0));
    if !drawn.iter().any(|(_, t, _, _)| t == "Plan") {
        eprintln!("  tabs drawn: {:?}", drawn.iter().map(|x| x.1.clone()).collect::<Vec<_>>());
    }
    check!(drawn.iter().any(|(_, t, _, _)| t == "Plan"));
    // (no tabs: no slots; a refused layout: none)
    check!(lyt_slots(&parse("grimoire-layout 1\nroot=1\nn.1=checklist\n"), &v, W, H, 300.0).is_empty());
    check!(lyt_slots(&parse("grimoire-layout 1\nneed=holograms\nroot=1\nn.1=tabs\n"), &v, W, H, 300.0).is_empty());
}

// Every date token on a page, dated and not (#527, "the date placeholders show up as that string in brackets"): a
// heading and a caption of all of them print the date's words, or nothing at all on a page with no date (not the
// braces, not the spaces between them).
fn tokens_drawn() {
    let all = LYT_DATE_TOKENS.iter().map(|t| format!("{{{t}}}")).collect::<Vec<_>>().join(" ");
    let d = parse(&format!("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3\nn.1.sizes=2000,*1\nn.2=heading\nn.2.text={all}\nn.3=paper\nn.3.caption={all}\n"));
    let undated = texts(&lyt_draw_list(&d, &LytVars::default(), W, H, 300.0));
    if !undated.is_empty() {
        eprintln!("  undated texts: {:?}", undated.iter().map(|x| x.1.clone()).collect::<Vec<_>>());
    }
    check!(undated.is_empty());
    let dated = texts(&lyt_draw_list(&d, &vars("date=2027-04-12\n"), W, H, 300.0));
    check!(dated.len() == 2);
    check!(dated.iter().all(|(_, t, _, _)| !t.contains('{') && !t.contains('}') && t.contains("2027") && t.contains("April")));
}

// The samples' pixels, hashed (recorded on the recording host, whose libm and fonts draw them; another host checks
// the rules above, not these): a change to how any block draws shows here first. Samples 0 and 6 re-recorded for the
// review's whole-cell fix (#493): a checklist's rows tile its region or start at its top, and a ruled paper's lines
// start a line under its top with none within half a line of its bottom edge.
const GOLDENS: [(usize, u64); 6] = [
    (0, 0x2d4a_b346_ed86_e301),
    (1, 0x6f2c_a3f2_f50e_42c2),
    (2, 0x23ee_81ff_8ac0_f179),
    (3, 0xd20e_9ed8_aa5d_e98c),
    (6, 0x305b_15c6_7456_23f0),
    (8, 0xe824_6ac3_0031_2643),
];
fn goldens() {
    let s = lyt_every_drawing();
    let print = std::env::var_os("GRIMOIRE_GOLDEN_PRINT").is_some();
    for (k, want) in GOLDENS {
        let got = fnv(&render(&s[k].0, &s[k].1, W, H, 300.0));
        if print {
            println!("    ({k}, 0x{got:016x}),");
        } else if RECORDING_HOST {
            if got != want {
                eprintln!("  sample {k}: 0x{got:016x}");
            }
            check!(got == want);
        }
    }
}

// Four presets of DESIGN Appendix A drawn on a Nomad's page (1404 x 1872 at 227 dpi), written as PGM pictures to
// GRIMOIRE_LAYOUT_PGM_DIR when it is set (for looking at; nothing is checked of them but that they draw), and the
// host's time for a whole page at 1860 x 2480 and 300 dpi.
const DAILY: &str = "grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3,4\nn.1.lines=1\nn.1.sizes=1400,*3,*1\n\
n.2=heading\nn.2.text={date}\nn.2.size=l\nn.3=across\nn.3.kids=5,6\nn.3.lines=1\nn.3.sizes=*2,*3\nn.5=schedule\n\
n.6=down\nn.6.kids=7,8,9,10\nn.6.sizes=800,*2,800,*5\nn.7=heading\nn.7.text=Top 3\nn.7.size=s\nn.8=checklist\nn.8.rows=3\nn.8.num=1\nn.8.pitch=900\n\
n.9=heading\nn.9.text=Tasks\nn.9.size=s\nn.10=checklist\nn.4=paper\nn.4.kind=10\n";
const WEEK: &str = "grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3\nn.1.lines=1\nn.1.sizes=1200,*1\nn.2=heading\nn.2.text={fmt.weekname}\nn.2.size=l\n\
n.3=across\nn.3.kids=4,5\nn.3.lines=1\nn.3.sizes=*3,*1\nn.4=repeat\nn.4.count=7\nn.4.each=day\nn.4.from=week\nn.4.lines=1\nn.4.kids=6\n\
n.6=across\nn.6.kids=7,8\nn.6.sizes=2200,*1\nn.7=heading\nn.7.text={wd} {d}\nn.7.size=s\nn.8=paper\nn.8.kind=5\nn.5=checklist\nn.5.caption=To do\n";
const PLANNER_MONTH: &str = "grimoire-layout 1\nroot=1\nn.1=across\nn.1.kids=2,3\nn.1.lines=1\nn.1.sizes=*1,1200\n\
n.2=down\nn.2.kids=4,5,6\nn.2.lines=1\nn.2.sizes=1400,*3,*1\nn.4=heading\nn.4.text={month} {year}\nn.4.size=l\nn.4.arrows=1\n\
n.5=month\nn.5.title=0\nn.5.weeknum=1\nn.5.link=1\nn.6=paper\nn.6.kind=5\nn.6.caption=Notes\nn.3=tabs\n";
const YEAR: &str = "grimoire-layout 1\nroot=1\nn.1=across\nn.1.kids=2,3\nn.1.lines=1\nn.1.sizes=*1,1200\n\
n.2=down\nn.2.kids=4,5\nn.2.lines=1\nn.2.sizes=1400,*1\nn.4=heading\nn.4.text={year}\nn.4.size=l\n\
n.5=repeat\nn.5.count=12\nn.5.each=month\nn.5.from=year\nn.5.cols=3\nn.5.gap=200\nn.5.kids=6\nn.6=month\nn.6.weeknum=0\nn.3=tabs\n";
fn presets_drawn() {
    let dir = std::env::var("GRIMOIRE_LAYOUT_PGM_DIR").ok();
    let presets = [
        ("daily", DAILY, "date=2027-01-04\nunit=day\n"),
        ("week", WEEK, "date=2027-01-04\nunit=week\n"),
        ("planner-month", PLANNER_MONTH, "date=2027-03-10\nunit=month\nstart=2027-01\nmonths=12\n"),
        ("planner-year", YEAR, "date=2027-01-01\nunit=year\nstart=2027-01\nmonths=12\n"),
    ];
    for (name, text, v) in presets {
        let d = parse(text);
        let v = vars(v);
        let (w, h) = (1404, 1872);
        let c = render(&d, &v, w, h, 227.0);
        check!(c.px.iter().any(|&p| p < 128) && lyt_solve(&d, &v, w, h, 227.0).cramped.is_empty());
        if let Some(dir) = &dir {
            let mut f = format!("P5\n{w} {h}\n255\n").into_bytes();
            f.extend_from_slice(&c.px[..(w * h) as usize]);
            check!(std::fs::write(format!("{dir}/{name}.pgm"), f).is_ok());
        }
    }
    // (and the fingerprint's samples, at their size)
    if let Some(dir) = &dir {
        for (k, (d, v)) in lyt_every_drawing().iter().enumerate() {
            let c = render(d, v, W, H, 300.0);
            let mut f = format!("P5\n{W} {H}\n255\n").into_bytes();
            f.extend_from_slice(&c.px[..(W * H) as usize]);
            check!(std::fs::write(format!("{dir}/sample-{k:02}.pgm"), f).is_ok());
        }
    }
    // the time for a whole page (the list built, then drawn again from it)
    let d = parse(DAILY);
    let v = vars("date=2027-01-04\n");
    let mut c = canvas(1860, 2480, 255);
    let t0 = std::time::Instant::now();
    lyt_render(&mut c, &d, &v, 1860, 2480, whole(1860, 2480), 300.0);
    let cold = t0.elapsed();
    let t1 = std::time::Instant::now();
    lyt_render(&mut c, &d, &v, 1860, 2480, whole(1860, 2480), 300.0);
    let warm = t1.elapsed();
    let t2 = std::time::Instant::now();
    let fp = lyt_fingerprint(1);
    let fpt = t2.elapsed();
    println!("    layout render 1860x2480@300: {:.1} ms first, {:.1} ms from the list; fingerprint {:.1} ms ({fp:x})", cold.as_secs_f64() * 1e3, warm.as_secs_f64() * 1e3, fpt.as_secs_f64() * 1e3);
}

#[test]
fn test_layoutdraw() {
    check!(font_init() == 0);
    i18n_set("en");
    paper_set_panel_ppi(0.0, 300.0);
    run!(samples_all_parse);
    run!(purity);
    run!(primitive_list_rules);
    run!(pixels_outside_text);
    run!(names_are_baked);
    run!(whole_cells);
    run!(schedule_falls_back);
    run!(month_grid);
    run!(tabs_tile);
    run!(links);
    run!(cost_refusal);
    run!(newer_and_unknown);
    run!(preview_has_lines);
    run!(fingerprint);
    run!(samples_cover_every_choice);
    run!(background_page_wide);
    run!(background_knockouts);
    run!(samples_cover_every_background);
    run!(frame_styles);
    run!(background_cost);
    run!(tab_words_and_slots);
    run!(tokens_drawn);
    run!(goldens);
    run!(presets_drawn);
    done();
}
