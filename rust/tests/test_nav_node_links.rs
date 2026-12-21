// Links from notebook pages to notes of Grimacs's (#492, DESIGN 3.2 and 3.3): the `id:` target, its carry by
// older versions, the outline line they carry, and the 12 KiB budget that keeps them inside every older build's
// 16 KiB of lines it does not read.
mod testlib;
use grimoire::prelude::*;
use testlib::*;

const ID: &str = "F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9";
const LINE: &str = "link.12=0a1b2c3d,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9";

fn target(id: &str) -> String {
    format!("id:{id}")
}

fn uuid(k: u32) -> String {
    format!("F1E2D3C4-B5A6-4978-8695-{k:012X}")
}

fn links_path(nb: &NotebookInfo) -> String {
    let mut dir = String::new();
    check!(store_notebook_dir(nb.id.as_str(), &mut dir, 700) == 0);
    format!("{dir}/links.ini")
}

fn fresh(nb: &NotebookInfo) -> Nav {
    let _ = std::fs::remove_file(links_path(nb));
    let mut n = Nav::default();
    nav_init(&mut n);
    check!(nav_load(nb.id.as_str(), &mut n) == 0 && n.links_writable);
    n
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

// A closed outline of `n` points around (x, y)..(x+w, y+h) with 4-digit coordinates (10 bytes each in its line).
fn ring(n: usize, r: Rect) -> LinkOutline {
    let mut o = LinkOutline { closed: true, ..Default::default() };
    for i in 0..n {
        let t = i as f32 * std::f32::consts::TAU / n as f32;
        let x = r.x as f32 + r.w as f32 * (0.5 + 0.5 * t.cos());
        let y = r.y as f32 + r.h as f32 * (0.5 + 0.5 * t.sin());
        o.xy[i] = (x.round() as i16, y.round() as i16);
    }
    o.n = n as u8;
    check!(o.valid() && o.within(r));
    o
}

/// What any 2.x build does with a links.ini line (DESIGN 3.3), written from its grammar: `link.<page id>=<seed>,`
/// then a target it reads when it is under 16 bytes or names another notebook (`n:`), else carries; `area.` and
/// `outline.` lines of a carried link carried with it; carry() refuses a line over 255 bytes, or one past 16 KiB of
/// carried lines. Returns the carried bytes, or None when a carry was refused (the older build would refuse to
/// write its links).
fn older_build_carry(text: &str) -> Option<Vec<u8>> {
    fn key(line: &str, prefix: &str) -> Option<(u32, u32, String)> {
        let rest = line.strip_prefix(prefix)?;
        let (pid, rest) = rest.split_once('=')?;
        let (seed, rest) = rest.split_once(',')?;
        let pid: u32 = pid.parse().ok().filter(|&p| p != 0)?;
        if seed.is_empty() || seed.len() > 8 || !seed.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        Some((pid, u32::from_str_radix(seed, 16).ok()?, rest.to_string()))
    }
    let mut carried: Vec<u8> = Vec::new();
    let mut keys: Vec<(u32, u32)> = Vec::new();
    let carry = |buf: &mut Vec<u8>, line: &str| {
        if line.len() > 255 || buf.len() + line.len() + 1 > 16 * 1024 {
            return false;
        }
        buf.extend_from_slice(line.as_bytes());
        buf.push(b'\n');
        true
    };
    for line in text.lines() {
        if let Some((pid, seed, t)) = key(line, "link.") {
            if t.len() >= 16 && !t.starts_with("n:") {
                keys.push((pid, seed));
                if !carry(&mut carried, line) {
                    return None;
                }
            }
        } else if let Some((pid, seed, _)) = key(line, "area.").or_else(|| key(line, "outline.")) {
            if keys.contains(&(pid, seed)) && !carry(&mut carried, line) {
                return None;
            }
        }
    }
    Some(carried)
}

fn targets_are_known_or_refused() {
    check!(nav_node_target(&target(ID)) == Some(ID));
    check!(target(ID).len() == 39);
    check!(nav_node_target("id:ABCDEFGHIJKLM") == Some("ABCDEFGHIJKLM")); // 13 bytes: the shortest
    check!(nav_node_target("id:ABCDEFGHIJKL").is_none()); // 12
    let longest = format!("id:{}", "A".repeat(60));
    check!(longest.len() == 63 && nav_node_target(&longest).is_some());
    check!(nav_node_target(&format!("id:{}", "A".repeat(61))).is_none());
    check!(nav_node_target("id:F1E2D3C4 B5A6-4978-8695").is_none()); // (a space)
    check!(nav_node_target("ID:F1E2D3C4-B5A6-4978-8695").is_none());
    check!(nav_node_target("p12").is_none() && nav_node_target("index").is_none());
}

fn node_lines_parse_as_known(nb: &NotebookInfo) {
    let path = links_path(nb);
    let long = format!("link.1=00000003,id:{}", "A".repeat(61)); // a 64-byte target: carried, as before
    let text = format!("{LINE}\narea.12=0a1b2c3d,100,200,300,400\noutline.12=0a1b2c3d,c,100:200,400:200,250:600\nlink.1=00000002,p1\n{long}\n");
    check!(std::fs::write(&path, &text).is_ok());
    let mut n = Nav::default();
    nav_init(&mut n);
    check!(nav_load(nb.id.as_str(), &mut n) == 0);
    let l = nav_link_get(&n, 12, 0x0a1b2c3d);
    check!(l.is_some_and(|l| l.target == target(ID).as_str() && l.has_area && l.area == rect(100, 200, 300, 400) && l.outline.n == 3));
    check!(nav_link_get(&n, 1, 2).is_some());
    check!(nav_link_get(&n, 1, 3).is_none());
    check!(n.links_unknown == format!("{long}\n").into_bytes());
    // Made and changed through the editor's calls; refused for an id too short or too long.
    let mut m = fresh(nb);
    check!(nav_link_set(&mut m, 2, 7, &target(ID)) == 0);
    check!(nav_link_set(&mut m, 2, 8, "id:ABCDEFGHIJKL") == -1);
    check!(nav_link_set(&mut m, 2, 9, &format!("id:{}", "A".repeat(61))) == -1);
    check!(nav_link_set(&mut m, 2, 7, "id:ABCDEFGHIJKLM") == 0);
    check!(nav_link_get(&m, 2, 7).is_some_and(|l| l.target == "id:ABCDEFGHIJKLM"));
    // Never a page here: no page index, no backlink to another notebook, and kept across notebooks as it is.
    check!(nav_link_page(&nav_link_get(&m, 2, 7).unwrap(), nb) == -1);
    check!(backlinks_of_links("other", &m.links, None).is_empty());
    check!(nav_target_across(&target(ID), "A", "B") == Some(target(ID)));
    check!(nav_target_into(&target(ID), "A", nb) == Some(target(ID)));
    nav_free(&mut n);
    nav_free(&mut m);
}

fn links_ini_reads_back_the_same_bytes(nb: &NotebookInfo) {
    let mut n = fresh(nb);
    check!(nav_link_set(&mut n, 1, 0x10, &target(ID)) == 0);
    check!(nav_link_set_area(&mut n, 1, 0x10, Some(rect(100, 200, 300, 400))) == 0);
    check!(nav_link_set_outline(&mut n, 1, 0x10, ring(8, rect(100, 200, 300, 400))) == 0);
    check!(nav_link_set(&mut n, 1, 0x11, "p2") == 0);
    check!(nav_link_set_area(&mut n, 1, 0x11, Some(rect(600, 200, 300, 400))) == 0);
    check!(nav_link_set(&mut n, 2, 0x12, &target(&uuid(1))) == 0);
    check!(nav_save_links(nb.id.as_str(), &mut n, nb) == 0);
    let first = std::fs::read(links_path(nb)).unwrap_or_default();
    check!(has(&first, LINE.replace("12=0a1b2c3d", "1=00000010").as_str()));
    let mut back = Nav::default();
    nav_init(&mut back);
    check!(nav_load(nb.id.as_str(), &mut back) == 0 && back.links_unknown.is_empty());
    check!(back.links == n.links);
    check!(nav_save_links(nb.id.as_str(), &mut back, nb) == 0);
    check!(std::fs::read(links_path(nb)).unwrap_or_default() == first);
    nav_free(&mut n);
    nav_free(&mut back);
}

fn has(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn older_builds_carry_them_byte_for_byte(nb: &NotebookInfo) {
    // DESIGN 3.2's own line, with an area and an outline, beside a link an older build reads.
    let text = format!("# Grimoire: links drawn on pages\nlink.12=00000001,p1\n{LINE}\narea.12=0a1b2c3d,100,200,300,400\noutline.12=0a1b2c3d,c,100:200,400:200,250:600\n");
    let node_lines = &text[text.find(LINE).unwrap()..];
    check!(older_build_carry(&text).is_some_and(|c| c == node_lines.as_bytes()));
    // The same through this build's own carry (link_key, carry(), the area and outline of a carried link): a target
    // of the same length and bytes that no version reads, written back exactly, after the links it reads.
    let stand_in = text.replace("id:", "zz:");
    check!(std::fs::write(links_path(nb), &stand_in).is_ok());
    let mut n = Nav::default();
    nav_init(&mut n);
    check!(nav_load(nb.id.as_str(), &mut n) == 0);
    let carried = stand_in[stand_in.find("link.12=0a1b2c3d,zz:").unwrap()..].as_bytes().to_vec();
    check!(n.links_unknown == carried);
    check!(nav_save_links(nb.id.as_str(), &mut n, nb) == 0);
    check!(std::fs::read(links_path(nb)).unwrap_or_default() == stand_in.into_bytes());
    nav_free(&mut n);
    // A notebook full to the budget: an older build carries every line of it.
    let mut f = fresh(nb);
    let mut k = 0;
    while nav_link_set(&mut f, 1 + k % 3, 0x100 + k, &target(&uuid(k))) == 0
        && nav_link_set_area(&mut f, 1 + k % 3, 0x100 + k, Some(rect(10, 20, 300, 400))) == 0
        && nav_link_set_outline(&mut f, 1 + k % 3, 0x100 + k, ring(40, rect(10, 20, 300, 400))) == 0 {
        k += 1;
    }
    check!(k > 10);
    nav_link_remove(&mut f, 1 + k % 3, 0x100 + k); // (the link of the step that was refused)
    check!(nav_node_carry_bytes(&f) <= NODE_CARRY_BUDGET);
    check!(nav_save_links(nb.id.as_str(), &mut f, nb) == 0);
    let full = String::from_utf8(std::fs::read(links_path(nb)).unwrap_or_default()).unwrap_or_default();
    let carried = older_build_carry(&full);
    check!(carried.as_ref().is_some_and(|c| c.len() == nav_node_carry_bytes(&f) && c.len() + 4 * 1024 <= 16 * 1024));
    nav_free(&mut f);
}

fn outlines_are_cut_to_a_line_older_builds_carry(nb: &NotebookInfo) {
    let area = rect(1000, 1000, 1500, 1500);
    let big = ring(64, area);
    check!(format!("outline.12=0a1b2c3d,{}", big.text()).len() > 255);
    // A link to a note: simplified to a line of at most 255 bytes, still in its area, still closed.
    let mut n = fresh(nb);
    check!(nav_link_set(&mut n, 12, 0x0a1b2c3d, &target(ID)) == 0);
    check!(nav_link_set_area(&mut n, 12, 0x0a1b2c3d, Some(area)) == 0);
    check!(nav_link_set_outline(&mut n, 12, 0x0a1b2c3d, big) == 0);
    let l = nav_link_get(&n, 12, 0x0a1b2c3d).unwrap();
    let line = format!("outline.12=0a1b2c3d,{}", l.outline.text());
    check!(line.len() <= 255 && line.len() > 200 && l.outline.closed && l.outline.within(area) && l.outline.n >= 3);
    // Its points are the ring's own, in order.
    let kept: Vec<(i16, i16)> = l.outline.xy[..l.outline.n as usize].to_vec();
    let mut at = 0;
    check!(kept.iter().all(|p| big.xy[at..64].iter().position(|q| q == p).map(|i| at += i + 1).is_some()));
    // A link to a page keeps the outline whole (2.x reads it); retargeted to a note, it is cut then.
    check!(nav_link_set(&mut n, 12, 0x99, "p1") == 0);
    check!(nav_link_set_area(&mut n, 12, 0x99, Some(area)) == 0);
    check!(nav_link_set_outline(&mut n, 12, 0x99, big) == 0);
    check!(nav_link_get(&n, 12, 0x99).unwrap().outline.n == 64);
    check!(nav_link_set(&mut n, 12, 0x99, &target(&uuid(9))) == 0);
    let l = nav_link_get(&n, 12, 0x99).unwrap();
    check!(format!("outline.12=00000099,{}", l.outline.text()).len() <= 255 && l.outline.n >= 3);
    // Restored whole (undo, a paste), the same.
    let mut whole = l;
    whole.seed = 0x9a;
    whole.outline = big;
    check!(nav_link_put(&mut n, &whole) == 0);
    check!(format!("outline.12=0000009a,{}", nav_link_get(&n, 12, 0x9a).unwrap().outline.text()).len() <= 255);
    // An open outline keeps its two ends.
    let mut open = big;
    open.closed = false;
    check!(nav_link_set_outline(&mut n, 12, 0x0a1b2c3d, open) == 0);
    let o = nav_link_get(&n, 12, 0x0a1b2c3d).unwrap().outline;
    check!(!o.closed && o.xy[0] == big.xy[0] && o.xy[o.n as usize - 1] == big.xy[63]);
    nav_free(&mut n);
}

fn the_budget_refuses_past_12_kib(nb: &NotebookInfo) {
    check!(NODE_CARRY_BUDGET == 12 * 1024);
    let mut n = fresh(nb);
    check!(nav_node_carry_bytes(&n) == 0);
    // The arithmetic: the bytes of their link, area and outline lines, line ends counted, as links.ini has them.
    check!(nav_link_set(&mut n, 12, 0x0a1b2c3d, &target(ID)) == 0);
    check!(nav_node_carry_bytes(&n) == LINE.len() + 1);
    check!(nav_link_set_area(&mut n, 12, 0x0a1b2c3d, Some(rect(100, 200, 300, 400))) == 0);
    check!(nav_node_carry_bytes(&n) == LINE.len() + 1 + "area.12=0a1b2c3d,100,200,300,400\n".len());
    check!(nav_link_set(&mut n, 12, 0x11, "p1") == 0); // (a link to a page counts nothing)
    let nodes: Vec<NavLink> = n.links.iter().filter(|l| nav_node_target(l.target.as_str()).is_some()).copied().collect();
    check!(nav_node_carry_bytes(&n) == nav_links_lines(&nodes).len());
    // Links to notes until the budget: the one past it is refused, and nothing changes.
    let mut k = 0u32;
    loop {
        let (pid, seed) = (1 + k / 60, 0x1000 + k);
        if nav_link_set(&mut n, pid, seed, &target(&uuid(k))) != 0 {
            break;
        }
        k += 1;
    }
    check!(nav_node_carry_bytes(&n) <= NODE_CARRY_BUDGET && nav_node_carry_bytes(&n) + 64 > NODE_CARRY_BUDGET);
    check!(k > 200 && nav_link_get(&n, 1 + k / 60, 0x1000 + k).is_none());
    // Then areas until one is refused: what is left is less than an area line.
    let mut refused = None;
    for j in 0..k {
        let (pid, seed) = (1 + j / 60, 0x1000 + j);
        if nav_link_set_area(&mut n, pid, seed, Some(rect(100, 200, 300, 400))) != 0 {
            refused = Some((pid, seed));
            break;
        }
    }
    check!(refused.is_some_and(|(pid, seed)| !nav_link_get(&n, pid, seed).unwrap().has_area));
    let used = nav_node_carry_bytes(&n);
    check!(used <= NODE_CARRY_BUDGET && used + "area.1=00001000,100,200,300,400\n".len() > NODE_CARRY_BUDGET);
    let before = n.links.clone();
    // A put and a copy of a page with links to notes, past it: refused too.
    let mut extra = nav_link_get(&n, 1, 0x1000).unwrap();
    extra.seed = 0x9999;
    check!(nav_link_put(&mut n, &extra) == -1);
    check!(nav_link_copy(&mut n, 1, 500) == -1);
    check!(n.links == before);
    // A link to a page, and a note's link changed for one as long, still go.
    check!(nav_link_set(&mut n, 12, 0x12, "p2") == 0);
    check!(nav_link_set(&mut n, 1, 0x1000, &target(&uuid(77777))) == 0);
    // Changed to a page, a note's link frees its bytes.
    check!(nav_link_set(&mut n, 1, 0x1001, "p3") == 0);
    check!(nav_node_carry_bytes(&n) < used);
    check!(nav_link_set(&mut n, 400, 1, &target(&uuid(88888))) == 0);
    // The whole set fits what an older build carries.
    check!(nav_save_links(nb.id.as_str(), &mut n, nb) == 0);
    let text = String::from_utf8(std::fs::read(links_path(nb)).unwrap_or_default()).unwrap_or_default();
    check!(older_build_carry(&text).is_some_and(|c| c.len() == nav_node_carry_bytes(&n)));
    nav_free(&mut n);
}

#[test]
fn test_nav_node_links() {
    let root = cformat!("%s/nav-node-%d", tl_tmp().as_str(), std::process::id() as i32);
    let _ = std::fs::remove_dir_all(&root);
    let mut nb = NotebookInfo::default();
    check!(store_init(&root) == 0 && store_create("Notes and pages", "", PAPER_MEDIUM, &mut nb) == 0);
    // (the pages the links are on: ids 1 to 500, which the saves keep as the notebook's own)
    nb.page_ids = (1..=500).collect();
    run!(targets_are_known_or_refused);
    for (name, f) in [
        ("node_lines_parse_as_known", node_lines_parse_as_known as fn(&NotebookInfo)),
        ("links_ini_reads_back_the_same_bytes", links_ini_reads_back_the_same_bytes),
        ("older_builds_carry_them_byte_for_byte", older_builds_carry_them_byte_for_byte),
        ("outlines_are_cut_to_a_line_older_builds_carry", outlines_are_cut_to_a_line_older_builds_carry),
        ("the_budget_refuses_past_12_kib", the_budget_refuses_past_12_kib),
    ] {
        eprintln!("- {name}");
        f(&nb);
    }
    check!(std::fs::remove_dir_all(&root).is_ok());
    done();
}
