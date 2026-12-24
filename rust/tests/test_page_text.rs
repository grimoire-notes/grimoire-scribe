// Not a port of a C test: typed text on pages (pagetext.rs, pagetextdraw.rs, docs/FORMAT.md "Typed text", issue #405) in
// page files and drawings. The boxes' own rules and the layout are tested in those modules.
//
// - A page without boxes is written byte for byte as before: over the fixtures' page files and a page made here.
// - A page with boxes is read back as written, its chunk in its place among the others; one that does not read, or is of
//   a later version, leaves the page read-only with its bytes kept.
// - The pictures (ignored: GRIMOIRE_TEXT_PICTURES=<folder>) and the time a page's text adds to its drawing (ignored).
mod testlib;
use grimoire::prelude::*;
use testlib::*;

const DPI: f32 = 300.0;
const W: i32 = 1860;
const H: i32 = 2480;
const FULL: Rect = Rect { x: 0, y: 0, w: W, h: H };

fn mm(v: f32) -> i32 {
    (v * DPI / 25.4 * T16 as f32).round() as i32
}

fn boxed(x: f32, y: f32, w: f32, size: f32, text: &str) -> TextBox {
    TextBox { x: mm(x), y: mm(y), w: mm(w), size: mm(size) as u32, text: text.to_string(), ..Default::default() }
}

fn put(p: &mut Page, b: TextBox) {
    page_text_set(p, b, DPI).expect("a box");
}

fn bytes_of(p: &Page) -> Vec<u8> {
    let mut v = Vec::new();
    assert_eq!(page_serialize(p, &mut v), 0);
    v
}

fn parsed(d: &[u8]) -> Box<Page> {
    let mut p: Option<Box<Page>> = None;
    assert_eq!(page_deserialize_quiet(d, &mut p), 0, "the page opens");
    p.unwrap()
}

fn line(p: &mut Page, t: ToolKind, pts: &[(f32, f32)]) {
    let mut prm = ToolParams::default();
    tool_params_default(t, &mut prm);
    let mut s = stroke_new(t, &prm, 0x405);
    let mut ms = 0;
    for w in pts.windows(2) {
        let n = ((w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) / 6.0).ceil().max(1.0) as i32;
        for k in 0..=n {
            let f = k as f32 / n as f32;
            ms += 4;
            stroke_append(&mut s, &PenSample { x: w[0].0 + (w[1].0 - w[0].0) * f, y: w[0].1 + (w[1].1 - w[0].1) * f, pressure: 0.5, t_ms: ms, ..Default::default() }, DPI);
        }
    }
    page_add(p, s);
}

fn a_page_without_boxes_is_as_before() {
    let mut seen = 0;
    for dir in ["tests/fixtures", "tests/beta_format", "tests/nbkfix"] {
        for f in walk(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir)) {
            if f.extension().is_none_or(|e| e != "qpg") {
                continue;
            }
            let d = std::fs::read(&f).unwrap();
            let mut p: Option<Box<Page>> = None;
            if page_deserialize_quiet(&d, &mut p) != 0 {
                continue;
            }
            let p = p.unwrap();
            if p.readonly {
                continue;
            }
            check!(p.text.is_none());
            let once = bytes_of(&p);
            check!(!once.windows(4).any(|w| w == TEXT_TAG));
            // (the oldest fixtures are of an earlier page version, which every save writes as this one's: as its next
            // save is)
            check!(bytes_of(&parsed(&once)) == once);
            seen += 1;
        }
    }
    check!(seen > 0);
    let mut p = page_new(W, H, PAPER_MEDIUM);
    line(&mut p, TOOL_FINELINER, &[(100.0, 100.0), (900.0, 300.0)]);
    p.tail = [b"note".as_slice(), &3u32.to_le_bytes(), b"abc"].concat();
    let before = bytes_of(&p);
    put(&mut p, boxed(10.0, 10.0, 80.0, 4.2, "words"));
    check!(bytes_of(&p) != before);
    check!(page_text_remove(&mut p, 1).is_some());
    check!(bytes_of(&p) == before);
}

fn walk(dir: std::path::PathBuf) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(p));
        } else {
            out.push(p);
        }
    }
    out.sort();
    out
}

fn a_page_with_boxes_reads_back() {
    let mut p = page_new(W, H, PAPER_MEDIUM);
    line(&mut p, TOOL_FINELINER, &[(100.0, 100.0), (900.0, 300.0)]);
    put(&mut p, TextBox { flags: TEXT_ON_RULES, ..boxed(30.0, 25.0, 100.0, 4.2, "# One\n- two") });
    put(&mut p, TextBox { face: 1, align: TEXT_RIGHT, ..boxed(30.0, 90.0, 100.0, 6.0, "three") });
    let d = bytes_of(&p);
    let q = parsed(&d);
    check!(!q.readonly && page_text(&q) == page_text(&p));
    check!(bytes_of(&q) == d);
    // among other chunks: in its place, and the others as they were
    let chunk = |tag: &[u8; 4], d: &[u8]| [tag.as_slice(), &(d.len() as u32).to_le_bytes(), d].concat();
    let ink = bytes_of(&{
        let mut i = page_new(W, H, PAPER_MEDIUM);
        line(&mut i, TOOL_FINELINER, &[(100.0, 100.0), (900.0, 300.0)]);
        *i
    });
    let t = text_chunk(page_text(&p));
    let whole = [ink.clone(), chunk(b"aaaa", b"1"), chunk(TEXT_TAG, &t), chunk(b"bbbb", b"22")].concat();
    let mut q = parsed(&whole);
    check!(!q.readonly && page_text(&q).len() == 2 && bytes_of(&q) == whole);
    check!(page_text_remove(&mut q, 1).is_some() && page_text_remove(&mut q, 2).is_some());
    check!(bytes_of(&q) == [ink.clone(), chunk(b"aaaa", b"1"), chunk(b"bbbb", b"22")].concat());
    // one that does not read: read-only, its bytes kept, nothing drawn of it
    for bad in [chunk(TEXT_TAG, &t[..t.len() - 1]), chunk(TEXT_TAG, b""), chunk(TEXT_TAG, &[&[2u8], &t[1..]].concat())] {
        let q = parsed(&[ink.clone(), bad.clone()].concat());
        check!(q.readonly && q.text.is_none() && q.strokes.len() == 1 && q.tail == bad);
    }
    let twice = parsed(&[ink.clone(), chunk(TEXT_TAG, &t), chunk(TEXT_TAG, &t)].concat());
    check!(twice.readonly);
    // one with a face of a later version: read-only, drawn
    let mut later = t.clone();
    later[32] = 77;
    let q = parsed(&[ink, chunk(TEXT_TAG, &later)].concat());
    check!(q.readonly && page_text(&q).len() == 2);
    let mut q = q;
    check!(page_text_put(&mut q, boxed(1.0, 1.0, 50.0, 4.0, "no")) == Err(TextRefused::ReadOnly));
}

#[test]
fn test_page_text() {
    check!(font_init() == 0);
    run!(a_page_without_boxes_is_as_before);
    run!(a_page_with_boxes_reads_back);
    run!(boxes_in_a_layout);
    run!(pages_with_text_are_copied);
    run!(boxes_moved_and_sized);
    run!(a_lasso_takes_text_by_its_words);
    run!(text_placed_with_a_group);
    run!(a_group_with_text_goes_through_the_clipboard);
    run!(ink_and_text_are_one_step);
    done();
}

fn drawn(p: &Page) -> Canvas {
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, p.w, p.h), 0);
    page_render(&mut c, p, Rect { x: 0, y: 0, w: p.w, h: p.h }, DPI);
    c
}

fn save(p: &Page, name: &str) {
    let c = drawn(p);
    let path = std::ffi::CString::new(format!("{}/{name}.png", std::env::var("GRIMOIRE_TEXT_PICTURES").unwrap())).unwrap();
    // SAFETY: stbi_write_png reads c.h rows of c.w bytes at c.stride from c.px, which holds them, and writes the
    // NUL-terminated path we own.
    unsafe {
        grimoire::ffi_stb::stbi_write_png(path.as_ptr(), c.w, c.h, 1, c.px.as_ptr() as *const libc::c_void, c.stride);
    }
}

const LIST: &str = "# Reading list
- The tide tables, *second* edition
- **Rope and canvas**, all of it, and the notes at the back that say which knots hold when they are wet and which do not
  - chapter 4 again
  - the plates
1. A short history of lamps
2. Harbours of the north
10. The keeper's year

## To do
- [x] Return the atlas
- [ ] Ask about the [chart room](grimoire:n:a1:p2) key, jumping quickly past
- [ ] Copy `tide.csv` to the [[Tide tables]] note

---
Plain words after a rule, gjpqy \u{c0}\u{c9}.
```
for x in 1..4:
    print(x)
```
Done.";

#[test]
#[ignore]
fn faces_pictures() {
    font_init();
    for (i, _) in TEXT_FACES.iter().enumerate() {
        for (paper, name, flags) in [(PAPER_MEDIUM, "ruled", TEXT_ON_RULES), (PAPER_BLANK, "blank", 0)] {
            let mut p = page_new(W, H, paper);
            put(&mut p, TextBox { face: i as u16, flags, ..boxed(28.0, 12.0, 120.0, 4.2, LIST) });
            save(&p, &format!("face-{i}-{name}"));
        }
    }
    let mut p = page_new(W, H, PAPER_BLANK);
    put(&mut p, boxed(28.0, 12.0, 120.0, 4.2, LIST));
    page_text_set_editing(&mut p, Some((1, TypedLook::default())));
    save(&p, "editing");
}

/// A planner's day in a Custom layout: a dated heading, a line to write on, a schedule, a numbered checklist and ruled
/// paper with a margin.
const DAY: &str = "grimoire-layout 1\nroot=1\ntop=800\nside=700\nbottom=700\nn.1=down\nn.1.kids=2,7,3,4\nn.1.gap=300\nn.1.sizes=1200,900,*3,*2\n\
n.2=heading\nn.2.text={date}\nn.2.size=l\nn.2.rule=1\nn.7=heading\nn.7.text=Today:\nn.7.line=1\nn.7.size=m\n\
n.3=across\nn.3.kids=5,6\nn.3.gap=500\nn.5=schedule\nn.5.from=8\nn.5.to=18\nn.5.step=60\nn.5.clock=24\n\
n.6=checklist\nn.6.rows=9\nn.6.box=square\nn.6.pitch=800\nn.4=paper\nn.4.kind=5\nn.4.margin=1\nn.4.caption=Notes\nn.4.frame=thin\n";

fn day_page() -> Box<Page> {
    let mut p = page_new(W, H, PAPER_BLANK);
    let doc = lyt_parse(DAY.as_bytes()).ok().expect("the day's layout");
    let vars = lyt_vars_parse(b"date=2027-01-04\nunit=day\n").unwrap();
    assert!(lyt_page_set(&mut p, 7, LYT_ROLE_FIXED, &doc, Some(&vars)));
    p
}

/// The middle of the region of node `node`, page px.
fn middle(p: &Page, node: u16) -> (i32, i32) {
    let (doc, vars) = lyt_of_page(p).unwrap();
    let r = lyt_solve(&doc, &vars, p.w, p.h, DPI).boxes.iter().find(|b| b.node == node).unwrap().content;
    (r.x + r.w / 2, r.y + r.h / 2)
}

fn start(p: &mut Page, node: u16, text: &str) {
    let (x, y) = middle(p, node);
    let b = page_text_new_box(p, x, y, DPI);
    assert_eq!(b.region, node);
    put(p, TextBox { text: text.to_string(), ..b });
}

fn filled_day() -> Box<Page> {
    let mut p = day_page();
    start(&mut p, 7, "Quay repairs, and the *late* ferry");
    start(&mut p, 5, "Open the office\n\nWalk the north pier\nCall the [chandler](https://a.example)\n\n**Lunch**, with the pilots\n\nMinutes for the [harbour board](grimoire:n:a1:p2)");
    start(&mut p, 6, "Tar for the ladder\nNew bulbs, two\nLetter to the ferry\nTide tables to print\nKeys back to the office\nGrease");
    start(&mut p, 4, "# Board meeting\nThe crane is due in the spring; the **east** steps are to be closed until then.\n- lamps: `12 V`, not 24\n- ask about the gate");
    p
}

#[test]
#[ignore]
fn layout_pictures() {
    font_init();
    save(&filled_day(), "day");
    let mut p = day_page();
    for n in [7, 5, 6, 4] {
        start(&mut p, n, &"More words than this place has the room for, so they go on. ".repeat(30));
    }
    save(&p, "day-full");
    for (name, paper, x, y) in [("seyes", PAPER_SEYES, 700, 330), ("cornell", PAPER_CORNELL, 720, 330), ("narrow", PAPER_NARROW, 340, 300), ("wide", PAPER_WIDE, 340, 300), ("graph", PAPER_GRID, 340, 300)] {
        let mut p = page_new(W, H, paper);
        let b = page_text_new_box(&p, x, y, DPI);
        put(&mut p, TextBox { text: LIST.to_string(), ..b });
        save(&p, &format!("paper-{name}"));
    }
}

fn boxes_in_a_layout() {
    let p = filled_day();
    let (doc, vars) = lyt_of_page(&p).unwrap();
    let g = lyt_solve(&doc, &vars, p.w, p.h, DPI);
    let mut paper = Canvas::default();
    canvas_init(&mut paper, p.w, p.h);
    page_paper_render(&mut paper, &p, FULL, DPI);
    for b in page_text(&p) {
        let content = g.boxes.iter().find(|r| r.node == b.region).unwrap().content;
        check!(rect_contains_rect(content, b.rect()) && b.on_rules());
        let d = page_text_layout(&p, b.id, DPI).unwrap();
        check!(!d.more());
        for l in d.lines() {
            // (its line is drawn there: something dark 0.8 mm under its baseline, across the text)
            let y = l.baseline + 9;
            let dark = |y: i32| (l.x0..l.x1.max(l.x0 + 20)).filter(|&x| paper.px[(y * paper.stride + x) as usize] < 250).count() as i32;
            check!((y - 2..=y + 2).any(|y| dark(y) >= (l.x1 - l.x0) / 2));
        }
    }
    // the layout changed: the boxes go with their regions, and one whose region is gone stays, bound to none
    let mut q = p;
    let was: Vec<TextBox> = page_text(&q).to_vec();
    let other = DAY.replace("n.3.kids=5,6", "n.3.kids=6").replace("top=800", "top=2000");
    let cut = other.find("n.5=schedule").unwrap();
    let other = format!("{}{}", &other[..cut], &other[other.find("n.6=checklist").unwrap()..]);
    let doc = lyt_parse(other.as_bytes()).ok().expect("the other layout");
    check!(lyt_page_set(&mut q, 8, LYT_ROLE_FIXED, &doc, None));
    let now = page_text(&q);
    check!(now.len() == was.len() && now.iter().zip(&was).all(|(a, b)| a.id == b.id && a.text == b.text && a.size == b.size));
    // (as tall as its text from now on)
    check!(now[1].region == 0 && (now[1].x, now[1].y, now[1].w) == (was[1].x, was[1].y, was[1].w) && now[1].h > 0 && now[1].h < was[1].h);
    check!(now[2].region == 6 && now[2].rect().w > was[2].rect().w && now[2].rect().y > was[2].rect().y);
    // and that page reads back as it is
    let d = bytes_of(&q);
    check!(page_text(&parsed(&d)) == page_text(&q));
}

// Pages with typed text in notebooks: copied within one, copied to another (a link between two pages copied together goes
// to the other copy, any other where it went), their links in links.ini, and compacted with their boxes.
fn pages_with_text_are_copied() {
    let root = format!("{}/pagetext-{}", tl_tmp(), std::process::id());
    let _ = std::fs::remove_dir_all(&root);
    let (mut a, mut b) = (NotebookInfo::default(), NotebookInfo::default());
    check!(store_init(&root) == 0);
    check!(store_create("Harbour", "", PAPER_MEDIUM_NM, &mut a) == 0 && store_create("Lanterns", "", PAPER_BLANK, &mut b) == 0);
    check!(store_add_page(&mut a, 1, PAPER_MEDIUM_NM) == 0 && store_add_page(&mut a, 2, PAPER_BLANK) == 0);
    let id = a.id.as_str().to_string();
    let pids = a.page_ids.clone();
    let (mut w, mut h) = (0, 0);
    store_notebook_page_size(&a, &mut w, &mut h);
    let mut p = page_new(w, h, PAPER_MEDIUM_NM);
    let text = format!("[here](grimoire:n:{id}:p{}), [there](grimoire:n:{id}:p{}), [[Waves]]", pids[1], pids[2]);
    put(&mut p, boxed(12.0, 40.0, 120.0, 4.2, &text));
    line(&mut p, TOOL_BALLPOINT, &[(300.0, 1500.0), (900.0, 1500.0)]);
    check!(store_save_page(&a, 0, &p) == 0);
    let mut nav = Nav::default();
    nav_init(&mut nav);
    check!(nav_load(&id, &mut nav) == 0);
    check!(typed_links_make(&mut nav, None, &a, &p, pids[0], DPI).changes.len() == 2);
    check!(nav_save_links(&id, &mut nav, &a) == 0);
    // within the notebook: the file as it is
    let file = |n: &NotebookInfo, pid: u32| read_file(&format!("{root}/notebooks/{}/p{pid}.qpg", n.id.as_str())).unwrap();
    check!(store_duplicate_page(&mut a, 0, 1) == 0);
    check!(a.page_ids.len() == 4 && file(&a, a.page_ids[1]) == file(&a, pids[0]));
    // to the other notebook with the first page it links to, not the second
    let mut out = Vec::new();
    check!(store_copy_pages_to(&a, &pids[..2], &mut b, 1, &mut out) == 0);
    let bid = b.id.as_str().to_string();
    let mut q: Option<Box<Page>> = None;
    check!(store_load_page(&b, 1, w, h, &mut q) == 0);
    let q = q.unwrap();
    check!(page_text(&q)[0].text == format!("[here](grimoire:n:{bid}:p{}), [there](grimoire:n:{id}:p{}), [[Waves]]", out[1].to, pids[2]));
    check!(q.strokes.len() == 1 && !q.readonly);
    let mut res = NavCopyResult::default();
    check!(nav_copy_pages_across(&nav, &id, &out, &b, 1.0, 1.0, &mut res) == 0);
    let mut nb = Nav::default();
    nav_init(&mut nb);
    check!(nav_load(&bid, &mut nb) == 0);
    let links: Vec<(TypedLink, String)> = nb.links.iter().filter(|l| l.pid == out[0].to).map(|l| (l.typed.unwrap(), l.target.as_str().to_string())).collect();
    let has = |nth: u32, t: String| links.contains(&(TypedLink { text_box: 1, nth }, t));
    check!(links.len() == 2 && has(0, format!("p{}", out[1].to)) && has(1, format!("n:{id}:p{}", pids[2])));
    // and what the text says of the copy is what was copied: nothing to make again
    check!(typed_links_make(&mut nb, None, &b, &q, out[0].to, DPI).changes.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

/// The Text tool's frame: a box dragged, made wider and taller, and copied.
fn boxes_moved_and_sized() {
    // on ruled paper from line to line, its sides kept on the page
    let mut p = page_new(W, H, PAPER_MEDIUM);
    let b = page_text_new_box(&p, 300, 700, DPI);
    put(&mut p, TextBox { text: "Low water".into(), ..b });
    let b = page_text(&p)[0].clone();
    let r = b.rect();
    let rules = paper_text_rules(p.paper, p.h, DPI).unwrap();
    let on_line = |b: &TextBox| (0..80).any(|i| rules.y(i) + 1 == b.rect().y);
    check!(on_line(&b));
    let free = |to: (i32, i32)| page_text_moved(&p, &b, to, (r.x, r.y), to, DPI);
    check!(free((r.x, r.y)) == b);
    for dy in [3, 17, 40, 200, 333] {
        let m = free((r.x + 50, r.y + dy));
        check!(on_line(&m) && (m.rect().y - r.y - dy).abs() as f32 <= rules.pitch / 2.0 + 1.0);
        check!(m.rect().x == r.x + 50 && m.rect().w == r.w && m.id == b.id && m.text == b.text);
    }
    check!(free((-400, r.y)).rect().x == 0);
    check!(free((W, H * 2)).rect().x == W - r.w);
    let low = free((r.x, H * 2)).rect();
    check!(low.y < H && low.y > H - 200);
    // its width, 15 mm at least and to the page's side at most; its height, at least a line
    check!(page_text_wide(&p, &b, 900, DPI).rect().w == 900);
    check!((page_text_wide(&p, &b, 1, DPI).rect().w - mm(15.0) / T16).abs() <= 1);
    check!(page_text_wide(&p, &b, W * 2, DPI).rect().w == W - r.x);
    let t = page_text_tall(&p, &b, 400, DPI);
    check!(t.fixed_h() && t.rect().h == 400 && !b.fixed_h());
    check!(page_text_tall(&p, &b, 0, DPI).rect().h > 50);
    // a copy: from the next line, or where there is no room a little away
    let c = page_text_copy_of(&p, &b, DPI);
    check!(c.id == 0 && c.text == b.text && c.rect().x == r.x && on_line(&c));
    check!(((c.rect().y - r.y) as f32 - rules.pitch).abs() <= 1.0);
    let c = page_text_copy_of(&p, &free((r.x, H * 2)), DPI);
    check!(c.rect().x > r.x && c.rect().y < H);
    // in a layout: a region's box stays in it, takes another, or is bound to none
    let p = filled_day();
    let b = page_text(&p).iter().find(|b| b.region == 5).unwrap().clone();
    let (from, r) = (middle(&p, 5), b.rect());
    let drop = |at: (i32, i32)| page_text_moved(&p, &b, (r.x + at.0 - from.0, r.y + at.1 - from.1), from, at, DPI);
    check!(drop((from.0 + 30, from.1 + 60)) == b);
    let m = drop(middle(&p, 6));
    check!(m.region == 0 && m.rect().w == r.w); // (another box fills that one)
    let mut q = day_page();
    start(&mut q, 5, "Open the office");
    let b = page_text(&q)[0].clone();
    let m = page_text_moved(&q, &b, middle(&q, 6), from, middle(&q, 6), DPI);
    check!(m.region == 6 && m.on_rules() && m.rect() != b.rect());
    let m = page_text_moved(&q, &b, (r.x, 0), from, (from.0, 5), DPI);
    check!((m.region, m.cell) == (0, 0));
    // and one bound to none stays free where it is moved within a region it lies in
    let f = TextBox { region: 0, cell: 0, ..b.clone() };
    let m = page_text_moved(&q, &f, (r.x + 10, r.y + 200), from, (from.0 + 10, from.1 + 200), DPI);
    check!(m.region == 0);
    let m = page_text_wide(&q, &b, 500, DPI);
    check!(m.region == 0 && m.rect().w == 500);
}

fn a_lasso_takes_text_by_its_words() {
    let mut p = page_new(W, H, PAPER_BLANK);
    put(&mut p, boxed(20.0, 30.0, 120.0, 5.0, "The long pier\nand the boats"));
    put(&mut p, boxed(20.0, 90.0, 120.0, 5.0, "---"));
    let ring = |r: Rect| Lasso::new(&[(r.x as f32, r.y as f32), ((r.x + r.w) as f32, r.y as f32), ((r.x + r.w) as f32, (r.y + r.h) as f32), (r.x as f32, (r.y + r.h) as f32)]).unwrap();
    let d = page_text_layout(&p, 1, DPI).unwrap();
    let words = page_text_words_of(&p, &[1], DPI);
    let frame = d.text_box().rect();
    check!(words.w < frame.w / 2 && rect_contains_rect(d.bounds(), words) && d.words().len() == 2);
    check!(lasso_text(&p, &ring(rect_inflate(words, 4)), DPI) == [1]);
    // what is empty of its frame is not it, and neither are fewer than half its words
    let side = Rect { x: words.x + words.w + 10, w: frame.w - words.w, ..words };
    check!(lasso_text(&p, &ring(side), DPI).is_empty());
    check!(lasso_text(&p, &ring(Rect { w: words.w * 2 / 5, ..words }), DPI).is_empty());
    check!(lasso_text(&p, &ring(Rect { w: words.w * 3 / 4, ..words }), DPI) == [1]);
    // a rule drawn across is all its box has
    check!(lasso_text(&p, &ring(FULL), DPI) == [1, 2]);
}

fn text_placed_with_a_group() {
    let whole = |p: &Page, id: u32| page_text_layout(p, id, DPI).unwrap().lines().iter().map(|l| (l.start, l.end)).collect::<Vec<_>>();
    let mut p = page_new(W, H, PAPER_BLANK);
    put(&mut p, boxed(20.0, 30.0, 60.0, 5.0, "What the tide leaves on the long beach below the wall"));
    let was = page_text(&p)[0].clone();
    // moved: the same box elsewhere, to the pixel
    let to = page_text_placed(&p, &was, Spot { dx: 37.0, dy: 211.0, scale: 1.0 }, DPI);
    check!(to == TextBox { x: was.x + 37 * T16, y: was.y + 211 * T16, ..was.clone() });
    // grown and shrunk: its lines break where they did
    for k in [0.4, 0.73, 1.31, 2.0] {
        let b = page_text_placed(&p, &was, Spot { dx: 10.5, dy: -3.25, scale: k }, DPI);
        check!((b.size as f32 / was.size as f32 - k).abs() < 0.01);
        let mut q = page_new(W, H, PAPER_BLANK);
        put(&mut q, b);
        check!(whole(&q, 1) == whole(&p, 1));
    }
    // its frame's empty side past the page's edge is cut off, and its words stay where they are put
    for align in [TEXT_LEFT, TEXT_CENTER, TEXT_RIGHT] {
        let mut q = page_new(W, H, PAPER_BLANK);
        put(&mut q, TextBox { align, ..boxed(40.0, 30.0, 80.0, 5.0, "A note") });
        let words = page_text_words_of(&q, &[1], DPI);
        for dx in [W - words.x - words.w, -words.x] {
            let b = page_text_placed(&q, &page_text(&q)[0].clone(), Spot { dx: dx as f32, dy: 0.0, scale: 1.0 }, DPI);
            check!(b.x >= 0 && b.x + b.w <= W * T16);
            let mut r = page_new(W, H, PAPER_BLANK);
            put(&mut r, b);
            let now = page_text_words_of(&r, &[1], DPI);
            check!((now.x - words.x - dx).abs() <= 1 && (now.w - words.w).abs() <= 1 && now.h == words.h);
        }
    }
    // of several lines the same, and scaled after that
    let mut q = page_new(W, H, PAPER_BLANK);
    put(&mut q, boxed(20.0, 30.0, 60.0, 5.0, "What the tide leaves on the long beach below the wall"));
    let words = page_text_words_of(&q, &[1], DPI);
    let b = page_text_placed(&q, &page_text(&q)[0].clone(), Spot { dx: (W - words.x - words.w) as f32, dy: 0.0, scale: 1.0 }, DPI);
    check!(b.x + b.w <= W * T16 && b.w < was.w);
    put(&mut q, b.clone());
    check!(whole(&q, 1) == whole(&p, 1));
    for k in [0.31, 0.5, 0.77, 0.93] {
        put(&mut q, page_text_placed(&p, &b, Spot { dx: 0.0, dy: 0.0, scale: k }, DPI));
        check!(whole(&q, 1) == whole(&p, 1));
    }
    // on rules it begins on the line that is nearest, and never on one past the page's foot
    let mut r = page_new(W, H, PAPER_MEDIUM);
    let b = page_text_new_box(&r, 300, 600, DPI);
    put(&mut r, TextBox { text: "On a line".into(), ..b });
    let b = page_text(&r)[0].clone();
    let lines = |p: &Page| page_text_layout(p, 1, DPI).unwrap().lines()[0].baseline;
    let (from, pitch) = (lines(&r), paper_text_rules(PAPER_MEDIUM, H, DPI).unwrap().pitch);
    for dy in [3.0f32, 20.0, 45.0, 100.0, 333.0] {
        let to = page_text_placed(&r, &b, Spot { dx: 0.0, dy, scale: 1.0 }, DPI);
        put(&mut r, to);
        let by = (lines(&r) - from) as f32;
        check!((by - dy).abs() <= pitch / 2.0 + 2.0 && (by / pitch - (by / pitch).round()).abs() < 0.05);
    }
    let to = page_text_placed(&r, &b, Spot { dx: 0.0, dy: (H - b.rect().y - b.rect().h) as f32, scale: 1.0 }, DPI);
    check!(to.rect().y + to.rect().h <= H);
    // out of a region of a layout for good, however near it is put down
    let p = filled_day();
    let b = page_text(&p).iter().find(|b| b.region != 0).unwrap().clone();
    let to = page_text_placed(&p, &b, Spot { dx: 1.0, dy: 0.0, scale: 1.0 }, DPI);
    check!((to.region, to.cell) == (0, 0));
}

fn a_group_with_text_goes_through_the_clipboard() {
    let mut p = page_new(W, H, PAPER_BLANK);
    line(&mut p, TOOL_FINELINER, &[(300.0, 700.0), (600.0, 720.0)]);
    put(&mut p, boxed(20.0, 30.0, 60.0, 5.0, "One [way](grimoire:n:B:p2)"));
    put(&mut p, boxed(20.0, 50.0, 60.0, 5.0, "Another"));
    let mut g = lasso_lift(&p, &[0], Vec::new(), DPI);
    check!(g.text.is_empty());
    let bare = clipboard_bytes(&g).unwrap();
    check!(!bare.windows(4).any(|w| w == b"TEXT"));
    g.text = page_text(&p).to_vec();
    let bytes = clipboard_bytes(&g).unwrap();
    let back = clipboard_parse(&bytes).expect("it reads");
    check!(back.text == g.text && back.strokes.len() == 1 && back.box_ == g.box_);
    // text alone
    let alone = Group { strokes: Vec::new(), ink: 0, ..g.clone() };
    check!(clipboard_parse(&clipboard_bytes(&alone).unwrap()).is_some_and(|b| b.strokes.is_empty() && b.text == g.text));
    // cut short, followed by something else, or as a sticker: refused
    check!(clipboard_parse(&bytes[..bytes.len() - 3]).is_none());
    let mut more = bytes.clone();
    more.extend_from_slice(b"note\0\0\0\0");
    check!(clipboard_parse(&more).is_none());
    check!(clip_group_parse(&bytes, true).is_none() && clip_group_parse(&bare, true).is_some());
    // whether it is still where it was copied from
    check!(group_originals_on(&p, &alone));
    page_text_remove(&mut p, 1);
    page_text_remove(&mut p, 2);
    check!(!group_originals_on(&p, &alone));
    // and whether a page has room for it
    check!(page_text_room(&p, &g.text).is_ok());
    let many: Vec<TextBox> = (0..TEXT_BOXES_MAX).map(|k| boxed(20.0, k as f32, 60.0, 5.0, "a")).collect();
    check!(page_text_room(&p, &many).is_ok());
    put(&mut p, boxed(20.0, 30.0, 60.0, 5.0, "b"));
    check!(page_text_room(&p, &many) == Err(TextRefused::Boxes));
    let long = boxed(20.0, 30.0, 60.0, 5.0, &"a".repeat(TEXT_BOX_BYTES_MAX));
    check!(page_text_room(&p, &vec![long; 8]) == Err(TextRefused::PageFull));
}

fn ink_and_text_are_one_step() {
    let mut p = page_new(W, H, PAPER_BLANK);
    line(&mut p, TOOL_FINELINER, &[(300.0, 700.0), (600.0, 720.0)]);
    put(&mut p, boxed(20.0, 30.0, 60.0, 5.0, "One"));
    let was = bytes_of(&p);
    let mut h = History::default();
    history_init(&mut h);
    let boxes = page_text(&p).to_vec();
    let taken = page_remove(&mut p, 0);
    page_text_remove(&mut p, 1);
    history_push_lasso_text(&mut h, &p, &[0], vec![taken], &[], None, text_edit(&boxes, page_text(&p)));
    check!(h.undo.len() == 1 && history_step_words(&h.undo[0]) == "a lasso step (1 stroke off the page, 0 on, a box of text)");
    let gone = bytes_of(&p);
    let mut d = RECT_EMPTY;
    check!(history_undo(&mut h, &mut p, &mut d) && bytes_of(&p) == was);
    check!(rect_contains_rect(d, page_text_words_of(&p, &[1], DPI)) && d.y + d.h > 700);
    check!(history_redo(&mut h, &mut p, &mut d) && bytes_of(&p) == gone && page_text(&p).is_empty());
    // text alone is a step too
    let n = h.undo.len();
    history_push_lasso_text(&mut h, &p, &[], Vec::new(), &[], None, None);
    check!(h.undo.len() == n);
    put(&mut p, boxed(20.0, 30.0, 60.0, 5.0, "Two"));
    history_push_lasso_text(&mut h, &p, &[], Vec::new(), &[], None, text_edit(&[], page_text(&p)));
    check!(h.undo.len() == n + 1);
    history_free(&mut h);
}

/// What a page of 40 lines of text adds to page_render: the whole page drawn with it and without, the layouts kept and
/// made anew.
#[test]
#[ignore]
fn text_time() {
    font_init();
    let words = "The harbour wall was finished in the spring, and the boats\n".repeat(40);
    let mut p = page_new(W, H, PAPER_NARROW);
    line(&mut p, TOOL_FINELINER, &[(100.0, 100.0), (900.0, 300.0)]);
    let mut c = Canvas::default();
    canvas_init(&mut c, W, H);
    let mut best = |p: &mut Page, touch: bool| {
        let mut t = f64::MAX;
        for k in 0..15 {
            if touch {
                // (another width: laid out anew)
                let mut b = page_text(p)[0].clone();
                b.w += k + 1;
                page_text_put(p, b).unwrap();
            }
            let a = std::time::Instant::now();
            page_render(&mut c, p, FULL, DPI);
            t = t.min(a.elapsed().as_secs_f64() * 1000.0);
        }
        t
    };
    let bare = best(&mut p, false);
    put(&mut p, boxed(28.0, 8.0, 120.0, 3.6, &words));
    let n = page_text_layout(&p, 1, DPI).unwrap().lines().len();
    let kept = best(&mut p, false);
    let anew = best(&mut p, true);
    eprintln!("page {bare:.2} ms, with {n} lines {kept:.2} ms (+{:.2}), laid out anew {anew:.2} ms (+{:.2})", kept - bare, anew - bare);
}
