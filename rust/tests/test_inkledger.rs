// The ink ledger (src/inkledger.rs, issue #625; Rust only): root/ink-ledger.ini, what every page's ink adds up to.
// What counts is held to an outside witness, the page as it is drawn: a stroke counts exactly when leaving it out
// would show. Then the pass over a library: only what changed is read, erasing and compacting agree, runs of any
// length end in the same file, and nothing that does not read stops it.
mod testlib;
use grimoire::prelude::*;
use testlib::*;

const DPI: f32 = 300.0;

fn root() -> String {
    format!("{}/inkledger-{}", tl_tmp(), std::process::id())
}
fn ledger_path() -> String {
    format!("{}/ink-ledger.ini", root())
}

// A small generator of its own, so the cases are the same on every system.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
    fn f(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * (self.below(10_000) as f32 / 10_000.0)
    }
}

fn line(t: ToolKind, a: (f32, f32), b: (f32, f32), pressure: f32, seed: u32) -> Box<Stroke> {
    let mut prm = ToolParams::default();
    tool_params_default(t, &mut prm);
    let mut s = stroke_new(t, &prm, seed);
    let steps = ((b.0 - a.0).hypot(b.1 - a.1) / 10.0) as i32 + 1;
    for i in 0..=steps {
        let f = i as f32 / steps as f32;
        let q = PenSample { x: a.0 + (b.0 - a.0) * f, y: a.1 + (b.1 - a.1) * f, pressure, tilt_x: 10.0, tilt_y: -5.0, t_ms: i as u32 * 7 };
        stroke_append(&mut s, &q, DPI);
    }
    s
}
// The precise eraser (texture TOOL_ERASER), or white ink with a pen's texture.
fn erase(texture: ToolKind, a: (f32, f32), b: (f32, f32), pressure: f32, seed: u32) -> Box<Stroke> {
    let mut s = line(texture, a, b, pressure, 0);
    s.tool = TOOL_ERASER;
    s.seed = erase_seed(texture, seed);
    s.bbox = RECT_EMPTY;
    for q in std::mem::take(&mut s.pts) {
        stroke_append(&mut s, &q, DPI);
    }
    s
}
fn rubber(a: (f32, f32), b: (f32, f32), seed: u32) -> Box<Stroke> {
    erase(TOOL_ERASER, a, b, 1.0, seed)
}
// One of pixel art's runs of cells: a gray of `level`, or its white base.
fn cells(level: Option<u32>, x0: f32, x1: f32, y: f32) -> Box<Stroke> {
    let mut prm = ToolParams::default();
    tool_params_default(TOOL_BALLPOINT, &mut prm);
    (prm.size_min_mm, prm.size_max_mm) = (2.5, 2.5);
    let o = level.map_or(1.0, |l| l as f32 / 15.0);
    (prm.opacity_min, prm.opacity_max) = (o, o);
    let mut s = stroke_new(if level.is_some() { TOOL_BALLPOINT } else { TOOL_ERASER }, &prm, if level.is_some() { 5 } else { erase_seed(TOOL_BALLPOINT, 5) });
    s.ext[2] = TIP_BALLPOINT_CELLS;
    for x in [x0, x1] {
        stroke_append(&mut s, &PenSample { x, y, pressure: 1.0, ..Default::default() }, DPI);
    }
    s
}

const LOOKS: [InkLook; 4] = [
    InkLook::SMOOTH,
    InkLook { edges: InkEdges::Solid, gray: GrayInk::Smooth },
    InkLook { edges: InkEdges::Smooth, gray: GrayInk::Dots },
    InkLook { edges: InkEdges::Solid, gray: GrayInk::Dots },
];

// The page as it is drawn without the strokes `out` leaves out: in every look the settings give, with its paper and
// as its ink layer.
fn drawn(p: &Page, out: &dyn Fn(usize) -> bool) -> Vec<Vec<u8>> {
    let mut q = page_new(p.w, p.h, p.paper);
    for (_, s) in p.strokes.iter().enumerate().filter(|(i, _)| !out(*i)) {
        page_add(&mut q, s.clone());
    }
    let mut v = Vec::new();
    for look in LOOKS {
        for layers in [PAGE_LAYER_ALL, PAGE_LAYER_INK] {
            let mut c = Canvas::default();
            check!(canvas_init(&mut c, p.w, p.h) == 0);
            ink_look_as(look, || page_render_layers(&mut c, &q, Rect { x: 0, y: 0, w: p.w, h: p.h }, DPI, layers));
            v.push(c.px);
        }
    }
    v
}

fn judged(p: &Page) -> PageInk {
    let mut gone = vec![false; p.strokes.len()];
    check!(page_droppable(p, DPI, &mut gone) >= 0);
    page_ink(p, &gone, DPI)
}

// Random pages of ink, white ink and the eraser, close together so that much of it is erased, wholly or in part. The
// count is taken again without asking page_droppable anything: a pen's stroke that something erases counts when the
// page drawn without it is another picture, one nothing erases always counts.
fn a_stroke_counts_exactly_when_leaving_it_out_would_show() {
    let pens = [TOOL_PENCIL, TOOL_BALLPOINT, TOOL_FOUNTAIN, TOOL_FINELINER, TOOL_MARKER, TOOL_INK_PEN, TOOL_HIGHLIGHTER, TOOL_CHARCOAL];
    let (mut hidden, mut partly, mut white_hidden) = (0, 0, 0);
    for case in 0..90u64 {
        let mut r = Rng(0x9E37_79B9_7F4A_7C15 ^ (case + 1).wrapping_mul(0xBF58_476D_1CE4_E5B9));
        let mut p = page_new(360, 420, if case % 2 == 0 { PAPER_BLANK } else { PAPER_MEDIUM });
        for k in 0..7 + r.below(6) {
            let a = (r.f(40.0, 320.0), r.f(60.0, 360.0));
            let short = |r: &mut Rng, d: f32| ((a.0 + r.f(-d, d)).clamp(10.0, 350.0), (a.1 + r.f(-d, d)).clamp(10.0, 410.0));
            let seed = 100 * case as u32 + k;
            let s = match r.below(10) {
                0..=5 => {
                    let b = short(&mut r, 45.0);
                    line(pens[r.below(8) as usize], a, b, r.f(0.4, 1.0), seed)
                }
                6 => {
                    let b = short(&mut r, 60.0);
                    erase(pens[r.below(5) as usize], a, b, 1.0, seed)
                }
                _ => {
                    let b = short(&mut r, 160.0);
                    rubber(a, b, seed)
                }
            };
            page_add(&mut p, s);
        }
        let whole = drawn(&p, &|_| false);
        let mut want = [0u32; TOOL_COUNT];
        for i in 0..p.strokes.len() {
            let Some(pen) = stroke_pen(&p.strokes[i]) else { continue };
            let white = stroke_is_erase(&p.strokes[i]);
            let reached = p.strokes[i + 1..].iter().any(|e| stroke_is_erase(e) && rect_overlaps(e.bbox, p.strokes[i].bbox));
            let shows = drawn(&p, &|k| k == i) != whole;
            if shows || (!white && !reached) {
                want[pen.0 as usize] += 1;
                partly += (shows && reached && !white) as i32;
            } else if white {
                white_hidden += 1;
            } else {
                hidden += 1;
            }
        }
        let got = judged(&p);
        check!(got.pens == want);
        if got.pens != want {
            eprintln!("    case {case}: counted {:?}, drawn {want:?}", got.pens);
        }
    }
    // (the cases hold what the rule is about, or they prove nothing)
    eprintln!("    {hidden} strokes erased whole, {partly} in part, {white_hidden} of white ink that shows nothing");
    check!(hidden >= 25 && partly >= 100 && white_hidden >= 25);
}

fn what_is_no_stroke_of_a_pen_is_not_counted() {
    let mut p = page_new(1860, 2480, PAPER_MEDIUM);
    page_add(&mut p, line(TOOL_PENCIL, (300.0, 500.0), (900.0, 500.0), 0.7, 1));
    let one = page_ink(&p, &[], DPI);
    check!(one.pens[TOOL_PENCIL.0 as usize] == 1 && one.pens.iter().sum::<u32>() == 1);
    check!(one.mm == 50); // (600 px at 300 dpi)
    check!(one.ms == 60 * 7 + 7 || one.ms == 61 * 7);
    page_add(&mut p, rubber((1200.0, 500.0), (1300.0, 500.0), 2)); // the eraser
    page_add(&mut p, floor_marker_new(1)); // the lasso's mark
    page_add(&mut p, layer_marker_new(2)); // a layer's
    page_add(&mut p, line(TOOL_PENCIL, (5000.0, 5000.0), (5100.0, 5000.0), 0.7, 3)); // off the page
    page_add(&mut p, stroke_new(TOOL_PENCIL, &ToolParams::default(), 4)); // no point
    check!(page_ink(&p, &[], DPI) == one);
    // Pixel art: no stroke of a pen, whatever it covers, and the page is still what most of the ink is.
    page_add(&mut p, cells(None, 300.0, 360.0, 900.0));
    page_add(&mut p, cells(Some(15), 300.0, 360.0, 900.0));
    let k = page_ink(&p, &[], DPI);
    check!(k.pens == one.pens && k.mm == one.mm && k.kind == one.kind);
    // White ink is a pen's stroke.
    page_add(&mut p, erase(TOOL_MARKER, (400.0, 490.0), (420.0, 510.0), 1.0, 5));
    let k = page_ink(&p, &[], DPI);
    check!(k.pens[TOOL_MARKER.0 as usize] == 1 && k.pens.iter().sum::<u32>() == 2);
    // A clock that says a stroke took an hour is not believed.
    let mut late = line(TOOL_PENCIL, (300.0, 700.0), (900.0, 700.0), 0.7, 6);
    late.pts.last_mut().unwrap().t_ms = 3_600_000;
    let ms = k.ms;
    page_add(&mut p, late);
    check!(page_ink(&p, &[], DPI).ms == ms);
}

// Handwriting's small strokes, in rows; `x0` where they start.
fn write_rows(p: &mut Page, rows: u32, x0: f32) {
    for r in 0..rows {
        for k in 0..40 {
            let (x, y) = (x0 + k as f32 * 30.0, 400.0 + r as f32 * 90.0);
            page_add(p, line(TOOL_INK_PEN, (x, y), (x + 14.0, y - 45.0), 0.6, r * 100 + k));
        }
    }
}

fn a_page_is_what_most_of_its_ink_is_for() {
    let blank = || page_new(1860, 2480, PAPER_BLANK);
    let kind = |p: &Page| page_ink(p, &[], DPI).kind;
    check!(kind(&blank()).is_none());
    let mut p = blank();
    page_add(&mut p, rubber((300.0, 300.0), (900.0, 300.0), 1));
    check!(kind(&p).is_none()); // (erasing is no ink)
    let mut p = blank();
    write_rows(&mut p, 6, 300.0);
    check!(kind(&p) == Some(InkKind::Notes));
    // Highlighting what is written, and white ink over it, change nothing, however long their lines.
    for r in 0..6 {
        page_add(&mut p, line(TOOL_HIGHLIGHTER, (200.0, 380.0 + r as f32 * 90.0), (1700.0, 900.0 + r as f32 * 90.0), 0.8, 900 + r));
        page_add(&mut p, erase(TOOL_MARKER, (200.0, 380.0), (1700.0, 2000.0), 1.0, 950 + r));
    }
    check!(kind(&p) == Some(InkKind::Notes));
    // The same page on a document's page is that document marked up, whatever is drawn on it.
    p.paper = paper_image(PAPER_ROLE_DOCUMENT, 1);
    check!(kind(&p) == Some(InkKind::MarkedUp));
    p.paper = paper_image(PAPER_ROLE_TEMPLATE, 1);
    check!(kind(&p) == Some(InkKind::Notes));
    let mut p = blank();
    for k in 0..30 {
        page_add(&mut p, line(TOOL_PENCIL, (300.0 + k as f32 * 20.0, 400.0), (500.0 + k as f32 * 20.0, 1400.0), 0.7, k));
    }
    write_rows(&mut p, 1, 300.0); // (a title over it)
    check!(kind(&p) == Some(InkKind::Drawing));
    // Lines ruled across the page are low, and no handwriting for it.
    let mut p = blank();
    for k in 0..8 {
        page_add(&mut p, line(TOOL_FINELINER, (200.0, 300.0 + k as f32 * 200.0), (1660.0, 300.0 + k as f32 * 200.0), 0.7, k));
    }
    check!(kind(&p) == Some(InkKind::Drawing));
    // Pixel art, by the length of its cells: a piece of 40 rows of 40 cells, over a line of handwriting, and a base
    // laid under its grays counted once.
    let mut p = blank();
    write_rows(&mut p, 1, 300.0);
    let pitch = 2.5 * DPI / 25.4;
    for r in 0..40 {
        let y = 1000.0 + r as f32 * pitch;
        page_add(&mut p, cells(None, 300.0, 300.0 + 39.0 * pitch, y));
        page_add(&mut p, cells(Some(9), 300.0, 300.0 + 39.0 * pitch, y));
        if r == 0 {
            check!(kind(&p) == Some(InkKind::Notes)); // (one row of cells is shorter than the writing; its base and its grays together are not)
        }
    }
    check!(kind(&p) == Some(InkKind::PixelArt));
    check!(page_ink(&p, &[], DPI).pens.iter().sum::<u32>() == 40);
}

// ---- the pass over a library ----

fn run_whole(l: &mut Ledger) -> LedgerRun {
    let r = inkledger_run(l, 600_000, &mut || true);
    check!(!r.more && l.at.is_none());
    r
}
fn total(l: &Ledger) -> u64 {
    inkledger_sum(l).strokes
}
fn save(nb: &NotebookInfo, i: i32, p: &Page) {
    check!(store_save_page(nb, i, p) == 0);
}
fn book(name: &str, pages: i32) -> NotebookInfo {
    let mut nb = NotebookInfo::default();
    check!(store_create(name, "", PAPER_MEDIUM, &mut nb) == 0);
    for i in 1..pages {
        check!(store_add_page(&mut nb, i, PAPER_MEDIUM) == 0);
    }
    nb
}
fn written(strokes: u32) -> Box<Page> {
    let mut p = page_new(1860, 2480, PAPER_MEDIUM);
    for k in 0..strokes {
        let (x, y) = (300.0 + (k % 30) as f32 * 40.0, 400.0 + (k / 30) as f32 * 90.0);
        page_add(&mut p, line(TOOL_INK_PEN, (x, y), (x + 14.0, y - 45.0), 0.6, k + 1));
    }
    p
}
// Three strokes, one erased whole and one in part.
fn erased() -> Box<Page> {
    let mut p = page_new(1860, 2480, PAPER_MEDIUM);
    page_add(&mut p, line(TOOL_BALLPOINT, (300.0, 500.0), (900.0, 520.0), 0.7, 11));
    page_add(&mut p, rubber((270.0, 505.0), (930.0, 515.0), 12));
    page_add(&mut p, line(TOOL_PENCIL, (300.0, 800.0), (900.0, 800.0), 0.8, 13));
    page_add(&mut p, rubber((600.0, 740.0), (610.0, 860.0), 14));
    page_add(&mut p, line(TOOL_MARKER, (300.0, 1200.0), (1300.0, 1800.0), 0.9, 15));
    p
}

fn erasing_takes_strokes_off_the_count_and_compacting_changes_nothing() {
    let nb = book("Erased", 3);
    let id = nb.id.as_str();
    save(&nb, 0, &erased());
    save(&nb, 1, &written(10));
    // A page the lasso moved ink on: its floors keep it out of compaction, so it stays listed.
    let mut moved = erased();
    page_add(&mut moved, floor_marker_new(1));
    page_add(&mut moved, line(TOOL_PENCIL, (300.0, 1800.0), (900.0, 1800.0), 0.8, 21));
    let mut over = rubber((270.0, 1800.0), (930.0, 1800.0), 22);
    over.ext[1] = 1;
    page_add(&mut moved, over);
    page_add(&mut moved, line(TOOL_PENCIL, (300.0, 2000.0), (900.0, 2000.0), 0.8, 23));
    save(&nb, 2, &moved);
    // Read in the moment between the editor's save and its listing: every stroke in the files counts.
    let mut l = Ledger::default();
    let r = run_whole(&mut l);
    check!(r.read == 3 && r.judged == 0 && total(&l) == 3 + 10 + 5);
    // Then the pages are listed: read again though no file changed, and the erased strokes are off the count.
    check!(compact_note_page(id, nb.page_ids[0]) == 0 && compact_note_page(id, nb.page_ids[2]) == 0);
    let r = run_whole(&mut l);
    check!(r.read == 2 && r.judged == 2 && total(&l) == 2 + 10 + 3);
    let before = inkledger_sum(&l);
    // Still listed, nothing changed: not judged again.
    check!(run_whole(&mut l).read == 0);
    // Compacted: page 1's file is another, and what it adds up to is the same. The lasso's page stays as it was.
    check!(bg_compact_pages(id, DPI) == 0);
    check!(compact_listed_pages(id) == Some(vec![nb.page_ids[2]]));
    let r = run_whole(&mut l);
    check!(r.read == 1 && r.judged == 0 && inkledger_sum(&l) == before);
    // From nothing, the same again.
    let mut fresh = Ledger::default();
    run_whole(&mut fresh);
    check!(fresh == l);
    // A list that does not read: any page may be on it, so every one read is judged.
    let list = format!("{}/notebooks/{id}/erased.txt", root());
    check!(std::fs::write(&list, vec![b'#'; 70 << 10]).is_ok());
    check!(compact_listed_pages(id).is_none());
    let mut fresh = Ledger::default();
    let r = run_whole(&mut fresh);
    check!(r.judged == 3 && inkledger_sum(&fresh) == before);
    check!(store_delete(id) == 0);
}

fn only_what_changed_is_read_again() {
    let (mut a, b) = (book("A", 4), book("B", 2));
    for i in 0..3 {
        save(&a, i, &written(10 + i as u32));
    }
    save(&b, 0, &written(5));
    let mut l = Ledger::default();
    let r = run_whole(&mut l);
    // (a page never written on is read too, as nothing)
    check!(r.looked == 6 && r.read == 6 && total(&l) == 10 + 11 + 12 + 5);
    let r = run_whole(&mut l);
    check!(r.looked == 6 && r.read == 0);
    save(&a, 1, &written(40));
    let r = run_whole(&mut l);
    check!(r.read == 1 && total(&l) == 10 + 40 + 12 + 5);
    // A page added and written, one deleted, a notebook deleted: what is in the library is what counts.
    check!(store_add_page(&mut a, 4, PAPER_MEDIUM) == 0);
    save(&a, 4, &written(7));
    check!(store_delete_page(&mut a, 0) == 0);
    let r = run_whole(&mut l);
    check!(r.read == 1 && total(&l) == 40 + 12 + 7 + 5);
    check!(store_delete(b.id.as_str()) == 0);
    check!(run_whole(&mut l).read == 0 && total(&l) == 40 + 12 + 7 && l.books.len() == 1);
    // A notebook whose notebook.ini does not read now keeps what is known of it.
    let ini = format!("{}/notebooks/{}/notebook.ini", root(), a.id.as_str());
    let aside = format!("{ini}.aside");
    check!(std::fs::rename(&ini, &aside).is_ok() && std::fs::create_dir(&ini).is_ok());
    let r = run_whole(&mut l);
    check!(r.unread == 1 && total(&l) == 40 + 12 + 7);
    check!(std::fs::remove_dir(&ini).is_ok() && std::fs::rename(&aside, &ini).is_ok());
    check!(store_delete(a.id.as_str()) == 0);
}

fn short_runs_end_where_a_long_one_does() {
    let (a, b) = (book("A", 3), book("B", 4));
    for (nb, n) in [(&a, 3), (&b, 4)] {
        for i in 0..n {
            save(nb, i, &written(3 + i as u32));
        }
    }
    let mut whole = Ledger::default();
    run_whole(&mut whole);
    // No time at all: each run still reads a page, and writes where it stopped; the next reads it back.
    let mut l = Ledger::default();
    let mut runs = 0;
    loop {
        let r = inkledger_run(&mut l, 0, &mut || true);
        runs += 1;
        check!(r.read == 1);
        check!(r.more == l.at.is_some() && inkledger_sum(&l).partial == r.more);
        l = inkledger_parse(inkledger_text(&l).as_bytes()).unwrap_or_default();
        if !r.more || runs > 20 {
            break;
        }
    }
    check!(runs == 7 && l == whole);
    // A page that never reads (no one may open it) is passed over once a pass, whatever the time: no run starts on
    // it again and again. What was known of it stays.
    use std::os::unix::fs::PermissionsExt;
    let path = format!("{}/notebooks/{}/p{}.qpg", root(), a.id.as_str(), a.page_ids[1]);
    save(&a, 1, &written(30));
    save(&a, 2, &written(31));
    check!(std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0)).is_ok());
    // SAFETY: geteuid has no preconditions. (root opens any file: nothing to see there)
    if unsafe { libc::geteuid() } != 0 {
        let mut runs = 0;
        let mut unread = 0;
        loop {
            let r = inkledger_run(&mut l, 0, &mut || true);
            runs += 1;
            unread += r.unread;
            if !r.more || runs > 20 {
                break;
            }
        }
        check!(runs == 2 && unread == 1);
        check!(total(&l) == total(&whole) - 5 + 31);
    }
    check!(std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).is_ok());
    run_whole(&mut l);
    check!(total(&l) == total(&whole) - 4 - 5 + 30 + 31);
    // Told to stop (Grimoire is gone): nothing more is read, and the pass is not done.
    save(&a, 0, &written(50));
    let was = total(&l);
    let r = inkledger_run(&mut l, 600_000, &mut || false);
    check!(r.more && r.read == 0 && total(&l) == was);
    check!(store_delete(a.id.as_str()) == 0 && store_delete(b.id.as_str()) == 0);
}

fn pages_that_hold_nothing_to_read_count_as_nothing() {
    let nb = book("Odd", 5);
    let path = |i: usize| format!("{}/notebooks/{}/p{}.qpg", root(), nb.id.as_str(), nb.page_ids[i]);
    save(&nb, 0, &written(8));
    let whole = std::fs::read(path(0)).unwrap_or_default();
    check!(std::fs::write(path(1), &whole[..whole.len() / 2]).is_ok()); // damage
    let mut newer = whole.clone();
    newer[4] = 3; // a later version's page: shown blank, never written
    check!(std::fs::write(path(2), &newer).is_ok());
    check!(std::fs::remove_file(path(3)).is_ok() && std::fs::create_dir(path(3)).is_ok()); // no file at all
    let f = std::fs::File::create(path(4)); // too heavy to show (sparse: it takes no room)
    check!(f.is_ok_and(|f| f.set_len(PAGE_FILE_MAX as u64 + 1).is_ok()));
    let mut l = Ledger::default();
    let r = run_whole(&mut l);
    check!(r.read == 5 && r.unread == 0 && total(&l) == 8);
    check!(run_whole(&mut l).read == 0); // (each once)
    // Nothing on disk is another: the pass only reads.
    check!(std::fs::read(path(0)).is_ok_and(|b| b == whole) && std::fs::read(path(2)).is_ok_and(|b| b == newer));
    check!(std::fs::metadata(path(1)).is_ok_and(|m| m.len() == whole.len() as u64 / 2));
    check!(store_delete(nb.id.as_str()) == 0);
}

fn typed_notes_count_by_their_length() {
    let notes = format!("{}/notes", root());
    let put = |name: &str, n: usize| check!(std::fs::write(format!("{notes}/{name}"), vec![b'a'; n]).is_ok());
    check!(std::fs::create_dir_all(format!("{notes}/daily")).is_ok());
    put("One.md", 500);
    put("daily/2026-12-21.org", 1500);
    put("list.txt", 400);
    for other in ["README.txt", ".hidden.md", "#One.md#", "picture.png"] {
        put(other, 90_000);
    }
    put("empty.md", 0);
    check!(std::os::unix::fs::symlink(&notes, format!("{notes}/round")).is_ok());
    let mut l = Ledger::default();
    run_whole(&mut l);
    check!(l.typed == (3, 2400));
    let t = inkledger_sum(&l);
    check!(t.pages == [0, 0, 0, 0, 2] && t.strokes == 0 && t.favourite().is_none());
    check!(t.mostly() == [(InkKind::Typed, 100)]);
    let _ = std::fs::remove_dir_all(&notes);
}

// ---- the job ----

fn wait() {
    let mut ms = 0;
    while bg_busy() && ms < 60_000 {
        bg_poll();
        sleep_ms(2);
        ms += 2;
    }
    check!(!bg_busy());
}

fn a_screen_asks_and_the_job_answers() {
    check!(inkledger_totals().is_none() && !std::path::Path::new(&ledger_path()).exists());
    let nb = book("Asked", 2);
    save(&nb, 0, &written(12));
    save(&nb, 1, &erased());
    check!(compact_note_page(nb.id.as_str(), nb.page_ids[1]) == 0);
    inkledger_refresh();
    inkledger_refresh(); // (once is enough)
    check!(bg_kind_count(BgKind::InkLedger) == 1);
    wait();
    let t = inkledger_totals().unwrap_or_default();
    check!(t.strokes == 14 && !t.partial && t.favourite() == Some(TOOL_INK_PEN));
    check!(t.pages == [1, 1, 0, 0, 0] && t.mostly() == [(InkKind::Notes, 50), (InkKind::Drawing, 50)] && t.mm > 0 && t.ms > 0);
    // Nothing changed: the file is not written again.
    let was = std::fs::read(ledger_path()).unwrap_or_default();
    let stamp = |p: &str| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let at = stamp(&ledger_path());
    sleep_ms(20);
    inkledger_refresh();
    wait();
    check!(stamp(&ledger_path()) == at);
    // It names no notebook, and says nothing of when.
    let text = String::from_utf8_lossy(&was).into_owned();
    check!(!text.contains("Asked"));
    // A ledger that does not read is built again; so is one that is no file, which a link there is.
    for bad in [&b"v=99\n"[..], b"v=1\nnb=../../x\n", b"\xff\xfe"] {
        check!(std::fs::write(ledger_path(), bad).is_ok() && inkledger_totals().is_none());
        inkledger_refresh();
        wait();
        check!(std::fs::read(ledger_path()).is_ok_and(|b| b == was));
    }
    let aside = format!("{}/elsewhere.ini", root());
    check!(std::fs::rename(ledger_path(), &aside).is_ok() && std::os::unix::fs::symlink(&aside, ledger_path()).is_ok());
    check!(inkledger_totals().is_none());
    check!(std::fs::write(&aside, b"untouched").is_ok());
    inkledger_refresh();
    wait();
    check!(std::fs::symlink_metadata(ledger_path()).is_ok_and(|m| m.is_file()));
    check!(std::fs::read(ledger_path()).is_ok_and(|b| b == was) && std::fs::read(&aside).is_ok_and(|b| b == b"untouched"));
    check!(store_delete(nb.id.as_str()) == 0);
}

// A library that takes many runs: each ends with pages left, is queued again, and lets a job queued meanwhile go
// first. (With no time for a run, each reads one page: GRIMOIRE_LEDGER_SLICE_MS, a simulator's build only.)
#[cfg(feature = "sim")]
fn a_long_pass_goes_on_run_after_run() {
    let nb = book("Long", 6);
    for i in 0..6 {
        save(&nb, i, &written(3 + i as u32));
    }
    let _ = std::fs::remove_file(ledger_path());
    std::env::set_var("GRIMOIRE_LEDGER_SLICE_MS", "0");
    inkledger_refresh();
    let (mut ended, mut partial, mut seen, mut asked, mut ms) = (Vec::new(), 0, 0, false, 0);
    while bg_busy() && ms < 60_000 {
        let mut k = -1;
        bg_poll_kind(Some(&mut k));
        if k >= 0 {
            ended.push(k);
        }
        if let Some(t) = inkledger_totals() {
            check!(t.strokes >= seen); // (what is there is never less than it was)
            partial += (t.partial && t.strokes > seen) as i32;
            seen = t.strokes;
            if !asked {
                asked = true;
                bg_mirror_pdf("nb-meanwhile", DPI, "/nonexistent/PDFs", false);
            }
        }
        sleep_ms(2);
        ms += 2;
    }
    std::env::remove_var("GRIMOIRE_LEDGER_SLICE_MS");
    check!(ended == [BgKind::MirrorPdf as i32, BgKind::InkLedger as i32]);
    let t = inkledger_totals().unwrap_or_default();
    check!(partial >= 3 && !t.partial && t.strokes == 3 + 4 + 5 + 6 + 7 + 8);
    check!(store_delete(nb.id.as_str()) == 0);
}

// Behind every other kind: a compaction that waits runs first, so what it takes out is not judged here as well.
fn the_ledger_waits_for_everything_else() {
    let nb = book("Behind", 1);
    save(&nb, 0, &erased());
    check!(compact_note_page(nb.id.as_str(), nb.page_ids[0]) == 0);
    bg_mirror_pdf("nb-first", DPI, "/nonexistent/PDFs", false); // (it starts at once)
    inkledger_refresh();
    bg_queue(BgKind::CompactPages, Some(nb.id.as_str()), None, DPI, false);
    bg_queue(BgKind::ImportFolder, Some(""), Some("/nonexistent/import/Book"), DPI, false);
    let mut order = Vec::new();
    let mut ms = 0;
    while bg_busy() && ms < 60_000 {
        let mut k = -1;
        bg_poll_kind(Some(&mut k));
        if k >= 0 {
            order.push(k);
        } else {
            sleep_ms(2);
            ms += 2;
        }
    }
    check!(order == [BgKind::MirrorPdf as i32, BgKind::ImportFolder as i32, BgKind::CompactPages as i32, BgKind::InkLedger as i32]);
    let l = std::fs::read(ledger_path()).ok().and_then(|t| inkledger_parse(&t)).unwrap_or_default();
    check!(total(&l) == 2 && l.books.iter().flat_map(|b| &b.pages).all(|e| !e.judged));
    check!(store_delete(nb.id.as_str()) == 0);
}

#[test]
fn test_inkledger() {
    let _ = std::fs::remove_dir_all(root());
    check!(store_init(&root()) == 0);
    // (every page as written a while ago: one written this moment is read again by the next pass whatever its file says)
    grimoire::filestamp::filestamp_later_for_tests(5);
    run!(a_stroke_counts_exactly_when_leaving_it_out_would_show);
    run!(what_is_no_stroke_of_a_pen_is_not_counted);
    run!(a_page_is_what_most_of_its_ink_is_for);
    run!(erasing_takes_strokes_off_the_count_and_compacting_changes_nothing);
    run!(only_what_changed_is_read_again);
    run!(short_runs_end_where_a_long_one_does);
    run!(pages_that_hold_nothing_to_read_count_as_nothing);
    run!(typed_notes_count_by_their_length);
    run!(a_screen_asks_and_the_job_answers);
    #[cfg(feature = "sim")]
    run!(a_long_pass_goes_on_run_after_run);
    run!(the_ledger_waits_for_everything_else);
    let _ = std::fs::remove_dir_all(root());
    done();
}
