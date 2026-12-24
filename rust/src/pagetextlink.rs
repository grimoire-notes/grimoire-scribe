//! The links typed on a notebook's pages, as the rest of Grimoire knows them (Rust only, issue #405). The text is the
//! truth: a link is its words and where it goes, in a box's markdown (pagetext.rs text_links). One that goes where
//! links.ini can say (a page of this notebook or another, the Index, a note by its id) is mirrored there as a link
//! like any other, with its rectangle on the page and one line more (`text.`, nav.rs TypedLink), so backlinks, the
//! Graph, the Links bar, the PDF and older versions know it. The mirror is made again from the text whenever the
//! text, its box or the page's size changes; links drawn by hand are never touched.
//!
//! A page of the text's own notebook is written with the notebook's id, as a page of any other is: the text means the
//! same wherever it is read. The Index is `grimoire:index`.

use crate::notelink::{link_target, link_text, LinkTo};
use crate::prelude::*;
use crate::textview::Dialect;

/// The Index of the notebook a text is in, as a link's target.
const INDEX: &str = "grimoire:index";

/// Where a typed link goes, as links.ini of notebook `nb` has it: a title that names one note is that note's id. None for
/// any other title, a file, a web address, or a target longer than its lines hold. A page of nb that is gone keeps the
/// notebook's id, so it is shown as gone.
pub fn typed_target(to: &LinkTo, nb: &NotebookInfo) -> Option<String> {
    let t = match to {
        LinkTo::Page(n, pid) if *n == nb.id.as_str() && nb.page_ids.contains(pid) => cformat!("p%u", *pid),
        LinkTo::Page(n, pid) => nav_notebook_target(n, *pid)?,
        LinkTo::Node(id) => format!("id:{id}"),
        LinkTo::Title(t) => format!("id:{}", crate::roam::roam_title_one(t)?),
        LinkTo::Web(u) if u == INDEX => "index".to_string(),
        _ => return None,
    };
    let known = t == "index" || target_page(t.as_bytes()) != 0 || nav_external_target(&t).is_some() || nav_node_target(&t).is_some();
    (known && t.len() < NAV_TARGET_LEN).then_some(t)
}

/// What a place is called with no notebook open: a note's title, a file's name, a page by its notebook, an address.
pub fn typed_place(to: &LinkTo) -> String {
    match to {
        LinkTo::Title(t) => t.clone(),
        LinkTo::File(p, _) => crate::nodepick::file_title(p),
        LinkTo::Node(id) => linkbar_node_label(id),
        LinkTo::Page(nb, pid) => nav_notebook_target(nb, *pid).and_then(|t| nav_target_label(&t)).unwrap_or_else(|| tr("Page not here").to_string()),
        LinkTo::Web(u) if u == INDEX => tr("The Index").to_string(),
        LinkTo::Web(u) => u.clone(),
    }
}

/// The same the other way: links.ini's target as a text of notebook `nb` has it.
pub fn typed_to(target: &str, nb: &str) -> Option<LinkTo> {
    if target == "index" {
        return Some(LinkTo::Web(INDEX.to_string()));
    }
    if let Some(id) = nav_node_target(target) {
        return Some(LinkTo::Node(id.to_string()));
    }
    let own = nav_notebook_target(nb, target_page(target.as_bytes()));
    nav_external_target(own.as_deref().unwrap_or(target)).map(|(n, pid)| LinkTo::Page(n.to_string(), pid))
}

/// The text with its link `nth` going to `to`, its words as they were. None: there is no such link, or the target
/// cannot be written so that it reads back.
pub fn text_link_sent(text: &str, nth: usize, to: &LinkTo) -> Option<String> {
    let l = text_links(text).into_iter().nth(nth)?.at;
    let out = match l.desc {
        // `[words](target)`: the target alone changes
        Some(d) if d.1 < l.target.0 => format!("{}{}{}", &text[..l.target.0], link_target(to), &text[l.target.1..]),
        d => {
            let w = d.unwrap_or(l.target);
            format!("{}{}{}", &text[..l.start], link_text(to, &text[w.0..w.1], Dialect::Md), &text[l.end..])
        }
    };
    text_links(&out).get(nth).is_some_and(|k| k.at.to == *to).then_some(out)
}

/// The text with its link `nth` gone and its words left.
pub fn text_link_removed(text: &str, nth: usize) -> Option<String> {
    let l = text_links(text).into_iter().nth(nth)?.at;
    let w = l.desc.unwrap_or(l.target);
    Some(format!("{}{}{}", &text[..l.start], &text[w.0..w.1], &text[l.end..]))
}

/// The outline of a link over several lines, from its rectangles, top to bottom: each line's box, meeting the next
/// halfway between them. Empty for one line.
fn outline_of(rects: &[Rect], w: i32, h: i32) -> LinkOutline {
    if rects.len() < 2 {
        return LinkOutline::default();
    }
    let n = rects.len();
    let meet = |i: usize| (rects[i].y + rects[i].h + rects[i + 1].y) as f32 / 2.0;
    let top = |i: usize| if i == 0 { rects[0].y as f32 } else { meet(i - 1) };
    let end = |i: usize| if i + 1 == n { (rects[i].y + rects[i].h) as f32 } else { meet(i) };
    let mut p = Vec::with_capacity(4 * n);
    for (i, r) in rects.iter().enumerate() {
        p.extend([((r.x + r.w) as f32, top(i)), ((r.x + r.w) as f32, end(i))]);
    }
    for (i, r) in rects.iter().enumerate().rev() {
        p.extend([(r.x as f32, end(i)), (r.x as f32, top(i))]);
    }
    LinkOutline::from_points(&p, true, w, h)
}

/// A typed link as links.ini is to have it, without its seed.
struct Want {
    typed: TypedLink,
    target: String,
    area: Rect,
    outline: LinkOutline,
}

/// The page's typed links links.ini can hold, whose words show on the page (a box may end before they come).
fn wanted(p: &Page, nb: &NotebookInfo, dpi: f32) -> Vec<Want> {
    let page = Rect { x: 0, y: 0, w: p.w.min(NAV_AREA_MAX), h: p.h.min(NAV_AREA_MAX) };
    let mut out = Vec::new();
    for b in page_text(p) {
        let links: Vec<(u32, String)> = text_links(&b.text).iter().filter_map(|l| Some((l.nth as u32, typed_target(&l.at.to, nb)?))).collect();
        if links.is_empty() {
            continue;
        }
        let places = page_text_layout_plain(p, b.id, dpi).map(|d| d.links()).unwrap_or_default();
        for (nth, target) in links {
            let Some(place) = places.iter().find(|q| q.nth == nth as usize) else { continue };
            let rects: Vec<Rect> = place.rects.iter().map(|&r| rect_intersect(r, page)).filter(|&r| !rect_is_empty(r)).collect();
            let area = rects.iter().fold(RECT_EMPTY, |a, &r| rect_union(a, r));
            if !nav_area_valid(area) {
                continue;
            }
            let o = outline_of(&rects, page.w, page.h);
            let outline = if o.within(area) { o } else { LinkOutline::default() };
            out.push(Want { typed: TypedLink { text_box: b.id, nth }, target, area, outline });
        }
    }
    out
}

/// What typed_links_make changed: each link before and after (None: not there), and how many typed links stay out of
/// links.ini for its limits (they work from the text).
#[derive(Clone, Debug, Default)]
pub struct TypedMade {
    pub changes: Vec<(Option<NavLink>, Option<NavLink>)>,
    pub left: usize,
}

/// Makes page p's (page pid of nb) typed links in `nav` again from its text. A link whose words or place changed keeps
/// its seed; new ones get one no ink and no other link of the page has (`docs`: the document's links too). Nothing
/// is written: the caller saves links.ini with the page. Nothing changes on a page that is read-only, or while
/// links.ini does not read.
pub fn typed_links_make(nav: &mut Nav, docs: Option<&DocLinks>, nb: &NotebookInfo, p: &Page, pid: u32, dpi: f32) -> TypedMade {
    let mut made = TypedMade::default();
    if p.readonly || !nav.links_writable || pid == 0 {
        return made;
    }
    let mut first = 0;
    let n = nav_links_of(nav, pid, &mut first);
    let was: Vec<NavLink> = nav.links[first as usize..(first + n) as usize].iter().filter(|l| l.typed.is_some()).copied().collect();
    let want = wanted(p, nb, dpi);
    if was.is_empty() && want.is_empty() {
        return made;
    }
    // Which link of before each is: the same place in the text and target, then the same target in its box, the same
    // place, and the same target in another box.
    let mut from: Vec<Option<usize>> = vec![None; want.len()];
    let mut used = vec![false; was.len()];
    let same_box = |o: &NavLink, w: &Want| o.typed.is_some_and(|t| t.text_box == w.typed.text_box);
    let rules: [&dyn Fn(&NavLink, &Want) -> bool; 4] = [
        &|o, w| o.typed == Some(w.typed) && o.target == w.target.as_str(),
        &|o, w| same_box(o, w) && o.target == w.target.as_str(),
        &|o, w| o.typed == Some(w.typed),
        &|o, w| o.target == w.target.as_str(),
    ];
    for rule in rules {
        for (k, w) in want.iter().enumerate() {
            if from[k].is_some() {
                continue;
            }
            if let Some(i) = (0..was.len()).find(|&i| !used[i] && rule(&was[i], w)) {
                (from[k], used[i]) = (Some(i), true);
            }
        }
    }
    for (o, _) in was.iter().zip(&used).filter(|(_, &u)| !u) {
        nav_link_remove(nav, pid, o.seed);
        made.changes.push((Some(*o), None));
    }
    let now = now_ms();
    // (those that were there first: at a limit, new ones stay out)
    let mut order: Vec<usize> = (0..want.len()).collect();
    order.sort_by_key(|&k| from[k].is_none());
    for k in order {
        let w = &want[k];
        let old = from[k].map(|i| was[i]);
        let seed = old.map_or_else(|| nav_new_seed_with(nav, docs, p, pid, (now ^ (w.typed.text_box << 12) ^ w.typed.nth).wrapping_mul(2654435761)), |o| o.seed);
        let l = NavLink { pid, seed, target: FixedStr::from_str(&w.target), area: w.area, has_area: true, outline: w.outline, typed: Some(w.typed) };
        if old == Some(l) {
            continue;
        }
        if nav_link_put(nav, &l) != 0 {
            made.left += 1;
            nav_link_remove(nav, pid, seed);
        }
        let new = nav_link_get(nav, pid, seed);
        if new != old {
            made.changes.push((old, new));
        }
    }
    made
}

/// The typed link at (x, y) of the page: the one whose words are there, or, with min_px, the nearest whose words' box
/// grown to min_px a side holds the point.
pub fn page_text_link_at(p: &Page, x: f32, y: f32, min_px: f32, dpi: f32) -> Option<(TypedLink, LinkTo, Vec<Rect>)> {
    let mut best: Option<(f32, TypedLink, Vec<Rect>)> = None;
    for b in page_text(p).iter().rev() {
        for l in page_text_layout_plain(p, b.id, dpi).map(|d| d.links()).unwrap_or_default() {
            for r in &l.rects {
                let (gx, gy) = (((min_px - r.w as f32) / 2.0).max(0.0), ((min_px - r.h as f32) / 2.0).max(0.0));
                let off = |v: f32, a: i32, n: i32| (a as f32 - v).max(v - (a + n) as f32).max(0.0);
                let (dx, dy) = (off(x, r.x, r.w), off(y, r.y, r.h));
                if dx <= gx && dy <= gy && best.as_ref().is_none_or(|b| dx + dy < b.0) {
                    best = Some((dx + dy, TypedLink { text_box: b.id, nth: l.nth as u32 }, l.rects.clone()));
                }
            }
        }
    }
    let (_, t, rects) = best?;
    let to = text_links(&page_text_get(p, t.text_box)?.text).into_iter().nth(t.nth as usize)?.at.to;
    Some((t, to, rects))
}

/// Whether a link of the page's text goes to one of `pids`, pages of notebook `src`.
pub fn page_text_links_among(p: &Page, src: &str, pids: &[u32]) -> bool {
    page_text(p).iter().any(|b| text_links(&b.text).iter().any(|l| matches!(&l.at.to, LinkTo::Page(n, pid) if n == src && pids.contains(pid))))
}

/// The page's typed links to pages of notebook `src` sent to those pages' copies in notebook `dst`, (page, copy) each:
/// Copy to notebook... with several pages. Whether any was.
pub fn page_text_links_to_copies(p: &mut Page, src: &str, dst: &str, copies: &[(u32, u32)]) -> bool {
    let mut boxes = page_text(p).to_vec();
    let mut any = false;
    for b in &mut boxes {
        for l in text_links(&b.text) {
            let LinkTo::Page(n, pid) = &l.at.to else { continue };
            let Some(&(_, to)) = copies.iter().find(|c| n == src && c.0 == *pid) else { continue };
            if let Some(t) = text_link_sent(&b.text, l.nth, &LinkTo::Page(dst.to_string(), to)).filter(|t| t.len() <= TEXT_BOX_BYTES_MAX) {
                b.text = t;
                any = true;
            }
        }
    }
    if any && text_chunk(&boxes).len() <= TEXT_CHUNK_MAX {
        page_text_replace(p, boxes);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const DPI: f32 = 300.0;

    fn book(id: &str, pages: &[u32]) -> NotebookInfo {
        NotebookInfo { id: FixedStr::from_str(id), page_ids: pages.to_vec(), ..Default::default() }
    }
    fn page_with(texts: &[&str]) -> Box<Page> {
        let mut p = page_new(1860, 2480, PAPER_BLANK);
        for (i, t) in texts.iter().enumerate() {
            let b = TextBox { x: 150 * T16, y: (200 + 500 * i as i32) * T16, w: 900 * T16, size: 50 * T16 as u32, text: t.to_string(), ..Default::default() };
            page_text_set(&mut p, b, DPI).unwrap();
        }
        p
    }
    fn fresh() -> Nav {
        let mut n = Nav::default();
        nav_init(&mut n);
        n
    }
    fn of(n: &Nav) -> Vec<(TypedLink, String, u32)> {
        let mut v: Vec<_> = n.links.iter().filter_map(|l| Some((l.typed?, l.target.as_str().to_string(), l.seed))).collect();
        v.sort_by_key(|e| (e.0.text_box, e.0.nth));
        v
    }
    fn retext(p: &mut Page, id: u32, text: &str) {
        let b = page_text_get(p, id).unwrap().clone();
        page_text_set(p, TextBox { text: text.to_string(), ..b }, DPI).unwrap();
    }

    #[test]
    fn a_target_and_the_texts_are_each_others() {
        let nb = book("aa01", &[1, 2, 7]);
        for (to, want) in [
            (LinkTo::Page("aa01".into(), 7), Some("p7")),
            (LinkTo::Page("aa01".into(), 9), Some("n:aa01:p9")),
            (LinkTo::Page("bb02".into(), 9), Some("n:bb02:p9")),
            (LinkTo::Node("0123-4567-89ab-cd".into()), Some("id:0123-4567-89ab-cd")),
            (LinkTo::Web("grimoire:index".into()), Some("index")),
            (LinkTo::Web("https://a.example".into()), None),
            (LinkTo::Title("Tides".into()), None),
            (LinkTo::Node("x".repeat(80)), None),
        ] {
            assert_eq!(typed_target(&to, &nb).as_deref(), want, "{to:?}");
            if let Some(w) = want {
                assert_eq!(typed_to(w, "aa01"), Some(to));
            }
        }
        assert_eq!(typed_to("q9", "aa01"), None);
    }

    #[test]
    fn a_link_is_sent_elsewhere_and_removed_in_the_text() {
        let to = LinkTo::Page("aa01".into(), 2);
        let t = "see [the *old* plan](grimoire:n:aa01:p7), [[id:0123-4567-89ab]] and [[id:0123-4567-89ab][a note]]";
        assert_eq!(text_link_sent(t, 0, &to).unwrap(), t.replace(":p7", ":p2"));
        assert_eq!(text_link_sent(t, 2, &to).unwrap(), t.replace("[[id:0123-4567-89ab][a note]]", "[a note](grimoire:n:aa01:p2)"));
        assert_eq!(text_link_removed(t, 0).unwrap(), t.replace("[the *old* plan](grimoire:n:aa01:p7)", "the *old* plan"));
        assert_eq!(text_link_removed(t, 2).unwrap(), t.replace("[[id:0123-4567-89ab][a note]]", "a note"));
        assert_eq!(text_link_removed(t, 3), None);
        // (a target with a space or a lone parenthesis in it is not written: it would not read back)
        assert_eq!(text_link_sent(t, 0, &LinkTo::Node("a) b".into())), None);
    }

    #[test]
    fn the_mirror_follows_the_text() {
        let nb = book("aa01", &[1, 2, 7]);
        let mut nav = fresh();
        assert_eq!(nav_link_set(&mut nav, 1, 77, "p2"), 0);
        let hand = nav.links[0];
        let mut p = page_with(&["go to [tides](grimoire:n:aa01:p7) or [the shop](https://a.example) or [maps](grimoire:n:bb02:p3)", "[[Boats]] `[x](grimoire:n:aa01:p2)`"]);
        let made = typed_links_make(&mut nav, None, &nb, &p, 1, DPI);
        assert_eq!((made.changes.len(), made.left), (2, 0));
        let v = of(&nav);
        assert_eq!(v.iter().map(|e| (e.0.text_box, e.0.nth, e.1.as_str())).collect::<Vec<_>>(), [(1, 0, "p7"), (1, 2, "n:bb02:p3")]);
        assert!(nav.links.iter().all(|l| l.typed.is_none() || l.has_area && l.area.h > 40));
        assert!(typed_links_make(&mut nav, None, &nb, &p, 1, DPI).changes.is_empty(), "the same text, the same links");
        // words before a link, and another link before it: both keep their seeds and move
        retext(&mut p, 1, "today [new](grimoire:n:aa01:p2), then [tides](grimoire:n:aa01:p7) or [maps](grimoire:n:bb02:p3)");
        let made = typed_links_make(&mut nav, None, &nb, &p, 1, DPI);
        assert_eq!(made.changes.len(), 3);
        let w = of(&nav);
        assert_eq!(w.iter().map(|e| (e.0.nth, e.1.as_str())).collect::<Vec<_>>(), [(0, "p2"), (1, "p7"), (2, "n:bb02:p3")]);
        assert_eq!((w[1].2, w[2].2), (v[0].2, v[1].2));
        // sent elsewhere in place: the seed stays
        let t = text_link_sent(&page_text_get(&p, 1).unwrap().text, 1, &LinkTo::Page("aa01".into(), 1)).unwrap();
        retext(&mut p, 1, &t);
        typed_links_make(&mut nav, None, &nb, &p, 1, DPI);
        assert_eq!((of(&nav)[1].1.as_str(), of(&nav)[1].2), ("p1", v[0].2));
        // the text gone, its links are; the one drawn by hand never changed
        page_text_replace(&mut p, Vec::new());
        assert_eq!(typed_links_make(&mut nav, None, &nb, &p, 1, DPI).changes.len(), 3);
        assert_eq!(nav.links, [hand]);
        // a read-only page's are left as they are
        let mut q = page_with(&["[tides](grimoire:n:aa01:p7)"]);
        q.readonly = true;
        assert!(typed_links_make(&mut nav, None, &nb, &q, 1, DPI).changes.is_empty() && nav.links.len() == 1);
    }

    #[test]
    fn a_link_over_lines_has_an_outline() {
        let nb = book("aa01", &[1, 7]);
        let mut nav = fresh();
        let p = page_with(&["then we went [past the lighthouse and over the hill](grimoire:n:aa01:p7) there"]);
        typed_links_make(&mut nav, None, &nb, &p, 1, DPI);
        let l = nav.links[0];
        let rects = page_text_layout(&p, 1, DPI).unwrap().links()[0].rects.clone();
        assert!(rects.len() == 2, "{rects:?}");
        assert!(l.outline.n >= 6 && l.outline.closed && l.outline.within(l.area));
        let hit = |x: i32, y: i32| {
            let mut out = NavLink::default();
            nav_link_at(&nav, &p, 1, x as f32, y as f32, 10.0, &mut out)
        };
        for r in &rects {
            assert!(hit(r.x + 3, r.y + r.h / 2) && hit(r.x + r.w - 3, r.y + r.h / 2));
        }
        assert!(!hit(rects[0].x - 30, rects[0].y + 10), "the words before it on its first line");
        assert!(!hit(rects[1].x + rects[1].w + 30, rects[1].y + rects[1].h - 10), "the words after it on its last");
        // the same from the text
        let (t, to, _) = page_text_link_at(&p, rects[1].x as f32 + 3.0, rects[1].y as f32 + 9.0, 0.0, DPI).unwrap();
        assert_eq!((t.nth, to), (0, LinkTo::Page("aa01".into(), 7)));
        assert!(page_text_link_at(&p, 20.0, 20.0, 80.0, DPI).is_none());
    }

    #[test]
    fn past_the_limits_a_link_stays_in_the_text() {
        let nb = book("aa01", &[1, 7]);
        let mut nav = fresh();
        for i in 0..60 {
            assert_eq!(nav_link_set(&mut nav, 1, i + 1, "p7"), 0);
        }
        let text: Vec<String> = (0..9).map(|i| format!("[l{i}](grimoire:n:aa01:p7)")).collect();
        let p = page_with(&[&text.join(" ")]);
        let made = typed_links_make(&mut nav, None, &nb, &p, 1, DPI);
        assert_eq!((made.left, nav_links_of(&nav, 1, &mut 0)), (5, NAV_LINKS_PER_PAGE));
        assert!(typed_links_make(&mut nav, None, &nb, &p, 1, DPI).changes.is_empty());
        // what older versions carry of links.ini is never outgrown
        let mut nav = fresh();
        let mut pid = 1;
        let left = loop {
            let left = typed_links_make(&mut nav, None, &nb, &p, pid, DPI).left;
            if left > 0 {
                break left;
            }
            pid += 1;
        };
        assert!(left <= 9 && nav.links.len() > 400, "{} links", nav.links.len());
        let lines: usize = nav.links.iter().map(|l| format!("text.{}={:08x},{},{}\n", l.pid, l.seed, l.typed.unwrap().text_box, l.typed.unwrap().nth).len()).sum();
        assert!(lines <= TYPED_CARRY_BUDGET && lines + 9 * 30 > TYPED_CARRY_BUDGET);
    }

    #[test]
    fn copied_pages_link_to_each_other() {
        let mut p = page_with(&["[a](grimoire:n:aa01:p7) [b](grimoire:n:aa01:p2) [c](grimoire:n:bb02:p7)"]);
        assert!(page_text_links_to_copies(&mut p, "aa01", "cc03", &[(7, 31), (1, 30)]));
        assert_eq!(page_text(&p)[0].text, "[a](grimoire:n:cc03:p31) [b](grimoire:n:aa01:p2) [c](grimoire:n:bb02:p7)");
        assert!(!page_text_links_to_copies(&mut p, "aa01", "cc03", &[(9, 31)]));
    }
}
