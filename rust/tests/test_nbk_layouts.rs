// test_nbk_layouts.rs: a Kindle notebook's layouts (issue #480). Each page of a Scribe notebook names the
// template it was written on, and the notebook holds each template's drawing as a vector graphic: nbk.rs reads
// it, nbkpaper.rs draws it, and the import gives each page an image paper of its layout, placed where the ink
// was written. A layout that does not read, or is not in the notebook, leaves its pages blank, and the import
// says how many. The notebooks are made here (tests/nbkfix): nothing of a real one. The last test keeps the
// notebook the scenario z_import_5_kindle_layouts imports (tests/fixtures/scen-kindle) what scenario_notebook
// makes: GRIMOIRE_WRITE_NBK_FIXTURE=1 writes it.
mod nbkfix;
use grimoire::nbk::{nbk_open, NbkCap, NbkDoc, NbkLayoutRef, NbkSeg, NBK_LAYOUT_BOUND, NBK_LAYOUT_OTHER};
use grimoire::nbkpaper::{layout_picture, NBK_PAPER_BOUND};
use nbkfix::kvg::{self, GRAY};
use nbkfix::*;
use std::sync::Mutex;

/// One test at a time: the store and stderr are the process's.
static ONE: Mutex<()> = Mutex::new(());

/// The Scribe's canvas, and the page it is imported to (at 300 dpi).
const CW: f64 = 15624.0;
const CH: f64 = 20832.0;
const PW: i32 = 1860;
const PH: i32 = 2480;

/// The gray of the layouts' lines as a gray screen shows it (Rec. 709 luma of 0x888888).
const LINE: u8 = 136;

fn on(fr: &[(String, u32, Vec<u8>)]) -> Vec<(&str, u32, Vec<u8>)> {
    fr.iter().map(|(id, t, v)| (id.as_str(), *t, v.clone())).collect()
}

/// A page `id` with three strokes of its own story, on the layout `layout` names: its fragments.
fn page(id: &str, layout: Option<Vec<u8>>, rng: &mut Rng) -> Vec<(String, u32, Vec<u8>)> {
    let (strokes, _) = strokes_of(rng, 3);
    let sid = format!("{id}-s");
    let mut fields = vec![(local("nmdl.canvas_width"), ion::int(15624)), (local("nmdl.canvas_height"), ion::int(20832))];
    if let Some(l) = layout {
        fields.push((local("nmdl.template_id"), l));
    }
    fields.push((141, ion::list(&[names(&sid)])));
    vec![(id.to_string(), 260, ion::structure(&fields)), (sid.clone(), 259, story(&sid, &strokes, None))]
}

fn named(id: &str) -> Option<Vec<u8>> {
    Some(ion::string(id))
}

/// The Scribe's own "none" (`$349`).
fn none() -> Option<Vec<u8>> {
    Some(ion::symbol(349))
}

/// A notebook of these fragments, its reading order the pages named, its templates and its own layout.
fn database(frags: &[(String, u32, Vec<u8>)], pages: &[&str], templates: &[&str], layout: Option<&str>) -> Vec<u8> {
    fingerprint(&small_notebook_on(&on(frags), pages, templates, layout).0)
}

fn opened(db: Vec<u8>) -> NbkDoc {
    nbk_open(db).unwrap_or_else(|e| panic!("the notebook opens: {e}"))
}

fn template(r: NbkLayoutRef) -> grimoire::nbk::NbkTemplate {
    match r {
        NbkLayoutRef::At(t) => t,
        other => panic!("a template page, not {other:?}"),
    }
}

fn px(p: &grimoire::bgimage::BgPicture, x: i32, y: i32) -> u8 {
    p.px[(y * p.w + x) as usize]
}

// ---- reading ----

// A page is on the template it names, a page that names none on the notebook's own, a page that names the
// Scribe's none on plain paper, and a page that names a template the notebook does not hold on a missing one.
// A template's drawing reads as it was written: its box, its shapes in order, their paths and paint.
#[test]
fn a_pages_layout_is_the_template_it_names() {
    let mut rng = Rng(0x4C41_5901);
    let mut frags = layout_rows(RULED, "ruled_1860x2480", kvg::ruled());
    frags.extend(layout_rows(DOTS, "dots_1860x2480", kvg::dots()));
    frags.extend(page("p-dots", named(DOTS), &mut rng));
    frags.extend(page("p-own", None, &mut rng));
    frags.extend(page("p-plain", none(), &mut rng));
    frags.extend(page("p-gone", named("lay-gone"), &mut rng));
    let mut doc = opened(database(&frags, &["p-dots", "p-own", "p-plain", "p-gone"], &[RULED, DOTS], Some(RULED)));
    assert_eq!(doc.page_count(), 4, "the template pages are not the notebook's");

    let pages: Vec<_> = (0..4).map(|i| doc.page(i).expect("the page reads")).collect();
    assert!(pages.iter().all(|p| p.strokes.len() == 3), "every page keeps its ink");
    let (dots, ruled) = (template(pages[0].layout), template(pages[1].layout));
    assert_eq!(pages[1].layout, doc.default_layout(), "a page that names none is on the notebook's own");
    assert_eq!(pages[2].layout, NbkLayoutRef::Plain);
    assert_eq!(pages[3].layout, NbkLayoutRef::Missing);
    assert_eq!((doc.layout_name(dots).as_str(), doc.layout_name(ruled).as_str()), ("dots", "ruled"), "the name, its size cut off");

    let l = doc.layout(ruled).expect("RULED reads");
    assert_eq!((l.w, l.h), (1860.0, 2480.0));
    assert_eq!(l.shapes.len(), kvg::RULE_LINES + 1, "its rules and its margin");
    let first = &l.shapes[0];
    assert_eq!(first.path, vec![NbkSeg::Move(0.0, kvg::RULE_TOP), NbkSeg::Line(1860.0, kvg::RULE_TOP)]);
    let pen = first.stroke.as_ref().expect("a rule is stroked");
    assert_eq!((pen.paint.argb, pen.width, pen.cap), (GRAY, kvg::RULE_WIDTH, NbkCap::Butt));
    assert!(first.fill.is_none(), "a stroked path with no fill is not filled (SVG)");

    let l = doc.layout(dots).expect("DOTS reads");
    assert_eq!(l.shapes.len(), 24 * 18, "a dot every DOT_STEP both ways");
    let dot = &l.shapes[0];
    assert!(matches!(dot.path[0], NbkSeg::Move(..)) && matches!(dot.path[1], NbkSeg::Cubic(..)) && dot.path[5] == NbkSeg::Close);
    assert_eq!((dot.fill.map(|f| f.argb), dot.stroke.is_none()), (Some(GRAY), true));

    // (and a notebook that names no layout of its own: a page that names none is on plain paper)
    let mut doc = opened(database(&frags, &["p-own"], &[RULED, DOTS], None));
    assert_eq!(doc.page(0).expect("the page reads").layout, NbkLayoutRef::Plain);
    assert_eq!(doc.default_layout(), NbkLayoutRef::Plain);
}

// A drawing holding anything this reader does not draw exactly (a shape of another kind, a property it does not
// know, a path that does not start with a move) does not read, nor does one past a bound.
#[test]
fn a_layout_holding_what_the_reader_does_not_draw_does_not_read() {
    let line = || kvg::line(0.0, 100.0, 1860.0, 100.0);
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("text", kvg::graphic(1860.0, 2480.0, &[ion::structure(&[(249, line()), (159, ion::symbol(274))])]), NBK_LAYOUT_OTHER),
        (
            "clip",
            kvg::graphic(1860.0, 2480.0, &[ion::structure(&[(249, line()), (75, ion::int(GRAY as u64)), (159, ion::symbol(273)), (local("nmdl.type"), ion::int(1))])]),
            NBK_LAYOUT_OTHER,
        ),
        ("nomove", kvg::graphic(1860.0, 2480.0, &[kvg::stroked(kvg::path(&[1.0, 5.0, 5.0]), GRAY, 4.0)]), NBK_LAYOUT_OTHER),
        ("far", kvg::graphic(1860.0, 2480.0, &[kvg::stroked(kvg::line(0.0, 0.0, 1e6, 0.0), GRAY, 4.0)]), NBK_LAYOUT_OTHER),
        ("nobox", kvg::graphic(0.0, 2480.0, &[kvg::stroked(line(), GRAY, 4.0)]), NBK_LAYOUT_OTHER),
        (
            "many",
            kvg::graphic(1860.0, 2480.0, &vec![kvg::stroked(line(), GRAY, 4.0); grimoire::nbk::NBK_LAYOUT_MAX_SHAPES + 1]),
            NBK_LAYOUT_BOUND,
        ),
    ];
    for (name, graphic, why) in cases {
        let id = format!("lay-{name}");
        let mut frags = layout_rows(&id, &format!("{name}_1860x2480"), graphic);
        frags.extend(page("p", named(&id), &mut Rng(7)));
        let mut doc = opened(database(&frags, &["p"], &[&id], None));
        let t = template(doc.page(0).expect("the page reads").layout);
        assert_eq!(doc.layout(t).err(), Some(why), "layout {name}");
    }
}

// ---- drawing ----

// A layout's picture has its lines where the template drew them on the Scribe's page: on a page the canvas's size
// at 300 dpi, pixel for pixel; on a page of another size, scaled as the ink is; a box of another shape than the
// page fitted inside it, centred.
#[test]
fn a_layouts_picture_has_its_lines_where_the_ink_is() {
    let mut rng = Rng(0x4C41_5902);
    let mut frags = layout_rows(RULED, "ruled_1860x2480", kvg::ruled());
    frags.extend(layout_rows(DOTS, "dots_1860x2480", kvg::dots()));
    frags.extend(layout_rows("lay-square", "square_1000x1000", kvg::graphic(1000.0, 1000.0, &[kvg::stroked(kvg::line(0.0, 500.0, 1000.0, 500.0), GRAY, 4.0)])));
    frags.extend(page("p-ruled", named(RULED), &mut rng));
    frags.extend(page("p-dots", named(DOTS), &mut rng));
    frags.extend(page("p-square", named("lay-square"), &mut rng));
    let mut doc = opened(database(&frags, &["p-ruled", "p-dots", "p-square"], &[RULED, DOTS, "lay-square"], None));
    let mut layout = |i| {
        let t = template(doc.page(i).expect("the page reads").layout);
        doc.layout(t).expect("the layout reads")
    };
    let (ruled, dots, square) = (layout(0), layout(1), layout(2));

    let p = layout_picture(&ruled, CW, CH, PW, PH).expect("RULED draws");
    assert_eq!((p.w, p.h, p.ch, p.px.len()), (PW, PH, 1, (PW * PH) as usize), "8-bit gray of the page's size");
    // (the first rule: 4 px about y 133.5, rows 132 to 134 wholly in it, 131 and 135 half)
    for y in 132..=134 {
        assert_eq!(px(&p, 1000, y), LINE, "row {y} is on the first rule");
    }
    for y in [131, 135] {
        assert!((LINE + 1..255).contains(&px(&p, 1000, y)), "row {y} is half on it");
    }
    for y in (126..=130).chain(136..=140) {
        assert_eq!(px(&p, 1000, y), 255, "row {y} is off it");
    }
    // (the margin, 4 px about x 270.5, between two rules)
    for x in 269..=271 {
        assert_eq!(px(&p, x, 1000), LINE, "column {x} is on the margin");
    }
    assert_eq!((px(&p, 266, 1000), px(&p, 274, 1000)), (255, 255));
    // (the last rule, at 133.5 + 20 x 111)
    assert_eq!((px(&p, 10, 2353), px(&p, 1850, 2353), px(&p, 10, 2348)), (LINE, LINE, 255));

    let p = layout_picture(&dots, CW, CH, PW, PH).expect("DOTS draws");
    assert_eq!(px(&p, 52, 52), LINE, "a dot's middle");
    assert_eq!(px(&p, 52 + 105 * 17, 52 + 105 * 23), LINE, "the last dot's");
    assert_eq!((px(&p, 105, 52), px(&p, 52, 105), px(&p, 0, 0)), (255, 255, 255), "between the dots");

    // A page of half the size: the rule at y 66.75, 2 px.
    let p = layout_picture(&ruled, CW, CH, PW / 2, PH / 2).expect("RULED draws at half the size");
    assert_eq!((p.w, p.h), (PW / 2, PH / 2));
    assert_eq!((px(&p, 500, 66), px(&p, 500, 63), px(&p, 500, 70)), (LINE, 255, 255));

    // A square box on a 3:4 page: fitted to the width and centred, its middle line at the page's middle.
    let p = layout_picture(&square, CW, CH, PW, PH).expect("the square box draws");
    assert_eq!((px(&p, 10, PH / 2), px(&p, 1850, PH / 2)), (LINE, LINE));
    assert_eq!((px(&p, 10, PH / 2 - 8), px(&p, 10, PH / 2 + 8)), (255, 255));
}

// A drawing whose outline or dashes are more than any template's is not drawn at all (NBK_PAPER_MAX_LENGTH,
// NBK_PAPER_MAX_DASHES): the bounds are reckoned before the first pixel.
#[test]
fn a_drawing_past_the_painters_bounds_is_not_drawn() {
    let long = kvg::graphic(1860.0, 2480.0, &vec![kvg::stroked(kvg::line(-9000.0, 0.0, 9000.0, 0.0), GRAY, 4.0); 300]);
    let fine = kvg::graphic(1860.0, 2480.0, &vec![kvg::dashed(kvg::line(0.0, 10.0, 1860.0, 10.0), GRAY, 4.0, &[0.01, 0.01]); 100]);
    for (name, graphic) in [("long", long), ("fine", fine)] {
        let id = format!("lay-{name}");
        let mut frags = layout_rows(&id, &format!("{name}_1860x2480"), graphic);
        frags.extend(page("p", named(&id), &mut Rng(9)));
        let mut doc = opened(database(&frags, &["p"], &[&id], None));
        let t = template(doc.page(0).expect("the page reads").layout);
        let l = doc.layout(t).expect("it reads: the reader's bounds are not the painter's");
        let at = std::time::Instant::now();
        assert_eq!(layout_picture(&l, CW, CH, PW, PH).err(), Some(NBK_PAPER_BOUND), "layout {name}");
        eprintln!("layout {name} refused in {:?}", at.elapsed());
    }
}

// ---- the import ----

/// What the code under test writes to stderr (grimoire.log) while f runs.
fn logged<R>(dir: &std::path::Path, f: impl FnOnce() -> R) -> (R, String) {
    let path = dir.join("captured.log");
    let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    // SAFETY: dup, open, dup2 and close on descriptor 2 and on descriptors this function opens and closes.
    let saved = unsafe {
        let saved = libc::dup(2);
        let fd = libc::open(c.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC, 0o644 as libc::c_uint);
        assert!(fd >= 0, "the log file opens");
        libc::dup2(fd, 2);
        libc::close(fd);
        saved
    };
    let r = f();
    // SAFETY: puts descriptor 2 back from the copy made above, and closes the copy.
    unsafe {
        libc::dup2(saved, 2);
        libc::close(saved);
    }
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    eprint!("{text}");
    (r, text)
}

/// The import of a folder holding `nbk`, as the import child runs it, into a fresh data root: its result, its
/// log, the notebook made (if any) and the temporary directory (for the caller to remove).
fn import(name: &str, nbk: &[u8]) -> (i32, String, Option<grimoire::prelude::NotebookInfo>, std::path::PathBuf) {
    let tmp = tmp_root(name);
    let root = tmp.join("grimoire");
    let folder = root.join("import").join("A Kindle notebook");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("nbk"), nbk).unwrap();
    assert_eq!(grimoire::prelude::store_init(root.to_str().unwrap()), 0);
    grimoire::prelude::store_set_device(300.0, PW, PH);
    let (rc, log) = logged(&tmp, || grimoire::bgwork_template::bg_import_folder(folder.to_str().unwrap(), 300.0));
    let mut list = Vec::new();
    grimoire::prelude::store_list(&mut list);
    (rc, log, list.into_iter().next(), tmp)
}

fn page_of(nb: &grimoire::prelude::NotebookInfo, i: usize) -> Box<grimoire::prelude::Page> {
    let mut page = None;
    assert_eq!(grimoire::prelude::store_load_page(nb, i as i32, nb.page_w, nb.page_h, &mut page), 0);
    page.unwrap_or_else(|| panic!("page {} reads", i + 1))
}

/// Page paper k of notebook nb as the editor draws it.
fn drawn(nb: &grimoire::prelude::NotebookInfo, k: grimoire::prelude::PaperKind) -> grimoire::bgimage::BgPicture {
    use grimoire::prelude::*;
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, nb.page_w, nb.page_h), 0);
    bgimage_render(&mut c, nb.id.as_str(), k, Rect { x: 0, y: 0, w: nb.page_w, h: nb.page_h });
    assert!(!bgimage_take_missing(), "the picture is there");
    BgPicture { px: c.px, w: c.w, h: c.h, ch: 1 }
}

fn files(dir: &std::path::Path, ext: &str) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == ext)).count())
}

// A notebook's pages import on their layouts: each an image paper made once for each layout (role 0, a template:
// a page added after it is on it too), drawn as the Scribe drew it, the notebook's own layout its paper, and the
// ink as it was.
#[test]
fn a_notebooks_layouts_import_as_its_pages_papers() {
    use grimoire::prelude::*;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (file, expect) = notebook(&Plan { pages: 6, stories_per_page: 1, strokes_per_story: 3, layouts: true }, 0x4C41_5903);
    let (rc, log, nb, tmp) = import("grimoire-nbk-layouts", &file);
    assert_eq!(rc, 0, "the notebook imports");
    assert!(log.contains(": 6 page(s) keep their layout, 2 layout(s) drawn\n"), "the import says so");
    let nb = nb.expect("a notebook");
    assert_eq!(nb.npages() as usize, expect.pages);

    let papers: Vec<PaperKind> = (0..expect.pages).map(|i| page_of(&nb, i).paper).collect();
    for (i, (&k, want)) in papers.iter().zip(&expect.layouts).enumerate() {
        assert!(paper_is_image(k) && k.0 >> 24 == 0x50, "page {} is on a template's picture, not {:#x}", i + 1, k.0);
        for (j, other) in expect.layouts.iter().enumerate() {
            assert_eq!(papers[j] == k, other == want, "pages {} and {}: one picture for each layout", i + 1, j + 1);
        }
        assert_eq!(page_of(&nb, i).strokes.len(), expect.strokes_by_page[i], "page {}'s ink", i + 1);
    }
    let own = papers[expect.layouts.iter().position(|l| *l == Some(RULED)).unwrap()];
    assert_eq!(nb.paper, own, "the notebook's own layout is its paper");

    let mut nbdir = String::new();
    assert_eq!(store_notebook_dir(nb.id.as_str(), &mut nbdir, 600), 0);
    let bg = std::path::Path::new(&nbdir).join("bg");
    assert_eq!(files(&bg, "png"), 2, "a picture for each layout");
    assert!(bg.join("index.ini").exists());
    let list = std::fs::read_to_string(bg.join("pages.ini")).expect("bg/pages.ini");
    for (&pid, &k) in nb.page_ids.iter().zip(&papers) {
        assert!(list.contains(&format!("p{pid}={}\n", k.0)), "bg/pages.ini names page {pid}'s paper");
    }

    let ruled = drawn(&nb, own);
    assert_eq!((ruled.w, ruled.h), (PW, PH));
    assert_eq!((px(&ruled, 1000, 133), px(&ruled, 1000, 129), px(&ruled, 270, 1000)), (LINE, 255, LINE), "RULED's rule, and its margin");
    let dots = drawn(&nb, papers[expect.layouts.iter().position(|l| *l == Some(DOTS)).unwrap()]);
    assert_eq!((px(&dots, 52, 52), px(&dots, 105, 52), px(&dots, 1000, 133)), (LINE, 255, 255), "DOTS's dot, and no rule");
    let _ = std::fs::remove_dir_all(&tmp);
}

// A layout that does not read leaves its pages blank, as does one the notebook does not hold, and a page on the
// Scribe's none is blank: the notebook still imports, and the import says how many pages and which layout, by
// its name alone.
#[test]
fn a_layout_that_does_not_read_leaves_its_pages_blank() {
    use grimoire::prelude::*;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut rng = Rng(0x4C41_5904);
    let odd = kvg::graphic(1860.0, 2480.0, &[ion::structure(&[(249, kvg::line(0.0, 100.0, 1860.0, 100.0)), (159, ion::symbol(274))])]);
    let mut frags = layout_rows("lay-odd", "odd_1860x2480", odd);
    frags.extend(layout_rows(RULED, "ruled_1860x2480", kvg::ruled()));
    frags.extend(page("p1", named("lay-odd"), &mut rng));
    frags.extend(page("p2", None, &mut rng));
    frags.extend(page("p3", named(RULED), &mut rng));
    frags.extend(page("p4", named("lay-gone"), &mut rng));
    frags.extend(page("p5", none(), &mut rng));
    let db = database(&frags, &["p1", "p2", "p3", "p4", "p5"], &["lay-odd", RULED], Some("lay-odd"));
    let (rc, log, nb, tmp) = import("grimoire-nbk-layouts-blank", &db);
    assert_eq!(rc, 0, "the notebook imports");
    assert!(log.contains(": 1 page(s) keep their layout, 1 layout(s) drawn\n"), "{log}");
    assert!(log.contains(": 2 page(s) left blank: layout odd does not read (it holds what this reader does not draw)\n"), "{log}");
    assert!(log.contains(": 1 page(s) left blank: their layout is not in the notebook\n"), "{log}");
    let nb = nb.expect("a notebook");
    let papers: Vec<PaperKind> = (0..5).map(|i| page_of(&nb, i).paper).collect();
    assert!(paper_is_image(papers[2]), "page 3 is on RULED");
    for i in [0, 1, 3, 4] {
        assert_eq!(papers[i], PAPER_BLANK, "page {} is blank", i + 1);
        assert_eq!(page_of(&nb, i).strokes.len(), 3, "page {} keeps its ink", i + 1);
    }
    assert_eq!(nb.paper, PAPER_BLANK, "the notebook's own layout does not read: its paper is blank");
    let _ = std::fs::remove_dir_all(&tmp);
}

// A layout past a bound, the reader's or the painter's, leaves its pages blank and the notebook imports.
#[test]
fn a_layout_past_a_bound_leaves_its_pages_blank() {
    use grimoire::prelude::*;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut rng = Rng(0x4C41_5905);
    let line = kvg::stroked(kvg::line(0.0, 100.0, 1860.0, 100.0), GRAY, 4.0);
    let layouts = [
        ("many", kvg::graphic(1860.0, 2480.0, &vec![line.clone(); grimoire::nbk::NBK_LAYOUT_MAX_SHAPES + 1])),
        ("long", kvg::graphic(1860.0, 2480.0, &vec![kvg::stroked(kvg::line(-9000.0, 0.0, 9000.0, 0.0), GRAY, 4.0); 300])),
        ("fine", kvg::graphic(1860.0, 2480.0, &vec![kvg::dashed(kvg::line(0.0, 10.0, 1860.0, 10.0), GRAY, 4.0, &[0.01, 0.01]); 100])),
    ];
    let mut frags = Vec::new();
    let mut ids = Vec::new();
    for (name, graphic) in layouts {
        let id = format!("lay-{name}");
        frags.extend(layout_rows(&id, &format!("{name}_1860x2480"), graphic));
        frags.extend(page(&format!("p-{name}"), named(&id), &mut rng));
        ids.push(id);
    }
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let db = database(&frags, &["p-many", "p-long", "p-fine"], &ids, None);
    let at = std::time::Instant::now();
    let (rc, log, nb, tmp) = import("grimoire-nbk-layouts-bound", &db);
    eprintln!("imported in {:?}", at.elapsed());
    assert_eq!(rc, 0, "the notebook imports");
    for name in ["many", "long", "fine"] {
        assert!(log.contains(&format!(": 1 page(s) left blank: layout {name} does not read (its drawing is past a bound)\n")), "{log}");
    }
    let nb = nb.expect("a notebook");
    for i in 0..3 {
        assert_eq!(page_of(&nb, i).paper, PAPER_BLANK, "page {} is blank", i + 1);
    }
    let mut nbdir = String::new();
    assert_eq!(store_notebook_dir(nb.id.as_str(), &mut nbdir, 600), 0);
    assert!(!std::path::Path::new(&nbdir).join("bg").exists(), "no picture is written");
    let _ = std::fs::remove_dir_all(&tmp);
}

// ---- the scenario's notebook ----

/// The notebook z_import_5_kindle_layouts imports: three pages, the first on the notebook's own layout (RULED,
/// naming none), the second on the Scribe's none, the third on GRID (naming it).
fn scenario_notebook() -> Vec<u8> {
    let mut rng = Rng(0x4C41_5906);
    let mut frags = layout_rows(RULED, "ruled_1860x2480", kvg::ruled());
    frags.extend(layout_rows("lay-grid", "grid_1860x2480", kvg::grid()));
    frags.extend(page("p1", None, &mut rng));
    frags.extend(page("p2", none(), &mut rng));
    frags.extend(page("p3", named("lay-grid"), &mut rng));
    database(&frags, &["p1", "p2", "p3"], &[RULED, "lay-grid"], Some(RULED))
}

#[test]
fn the_scenarios_kindle_notebook_is_what_the_generator_makes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/scen-kindle/Layouts/nbk");
    let want = scenario_notebook();
    if std::env::var_os("GRIMOIRE_WRITE_NBK_FIXTURE").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &want).unwrap();
        return;
    }
    let have = std::fs::read(&path).unwrap_or_default();
    assert!(have == want, "{} is not what scenario_notebook makes now (GRIMOIRE_WRITE_NBK_FIXTURE=1 writes it)", path.display());
}
