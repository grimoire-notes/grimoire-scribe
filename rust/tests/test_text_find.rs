// Not a port of a C test: the words typed on a notebook's pages, found by the Find sheet and the Library's search
// (textfind.rs, issue #405) in page files as the store writes them. The matching and a page file's end are tested there.
//
// - A notebook is read a little at a time, the open page's boxes from memory, and a page saved again is read again.
// - The time 500 pages of 20 lines take (ignored: printed; docs/DESIGN.md, Find, has it).
mod testlib;
use grimoire::prelude::*;
use grimoire::textfind::*;
use testlib::*;

const DPI: f32 = 300.0;

fn mm(v: f32) -> i32 {
    (v * DPI / 25.4 * T16 as f32).round() as i32
}

fn page_of(text: &str) -> Box<Page> {
    let mut p = page_new(1860, 2480, PAPER_BLANK);
    let b = TextBox { x: mm(20.0), y: mm(20.0), w: mm(120.0), size: mm(4.2) as u32, text: text.to_string(), ..Default::default() };
    page_text_set(&mut p, b, DPI).expect("a box");
    p
}

fn root(name: &str) -> std::path::PathBuf {
    let root = std::path::PathBuf::from(tl_tmp()).join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(store_init(root.to_str().unwrap()), 0);
    root
}

fn book(name: &str, pages: usize) -> NotebookInfo {
    let mut nb = NotebookInfo::default();
    assert_eq!(store_create(name, "", PAPER_BLANK, &mut nb), 0);
    for i in 1..pages {
        assert_eq!(store_add_page(&mut nb, i as i32, PAPER_BLANK), 0);
    }
    nb
}

fn read_all(nb: &NotebookInfo, open: Option<(u32, &[TextBox])>) -> TypedReader {
    let mut r = TypedReader::new(nb, open);
    while !r.done() {
        r.step(0); // (a page at a time)
    }
    r
}

fn a_notebook_is_read_page_by_page(nb: &NotebookInfo) {
    check!(store_save_page(nb, 0, &page_of("The ferry at noon\nand the ferry at ten")) == 0);
    check!(store_save_page(nb, 2, &page_of("- a **fer**ry ticket")) == 0);
    let mut r = TypedReader::new(nb, None);
    check!(!r.done());
    check!(!r.step(0));
    check!(r.pages.len() == 1);
    while !r.step(0) {}
    check!(r.done() && !r.step(0));
    check!(r.counts("ferry") == vec![(0, nb.page_ids[0], 2), (2, nb.page_ids[2], 1)]);
    check!(r.counts("noon and").is_empty());
    let q = words_fold("FERRY t");
    let said: Vec<(i32, String)> = r.found(&q).map(|(i, l)| (i, l.text.clone())).collect();
    check!(said == vec![(2, "a ferry ticket".to_string())]);
    // the open page as it is in memory, whatever its file has
    let open = page_of("No boat today");
    let r = read_all(nb, Some((nb.page_ids[0], page_text(&open))));
    check!(r.counts("ferry") == vec![(2, nb.page_ids[2], 1)]);
    check!(r.counts("boat") == vec![(0, nb.page_ids[0], 1)]);
    // a page saved again is another file
    check!(store_save_page(nb, 2, &page_of("- a bus ticket")) == 0);
    let r = read_all(nb, None);
    check!(r.counts("ferry") == vec![(0, nb.page_ids[0], 2)]);
    check!(r.counts("bus").len() == 1);
    let (found, pid) = found_in(nb, "ticket").expect("the page with it");
    check!(pid == nb.page_ids[2]);
    check!(found.ink.is_empty() && found.typed.done());
    check!(found_in(nb, "ferryman").is_none());
}

#[test]
fn words_typed_on_pages_are_found() {
    font_init();
    let root = root("text-find");
    let nb = book("Trips", 3);
    a_notebook_is_read_page_by_page(&nb);
    let _ = std::fs::remove_dir_all(root);
    done();
}

/// 500 pages of 20 typed lines, each page with `strokes` written ones: what the Find sheet reads at the first letter, and
/// then a letter's search of what was read.
#[test]
#[ignore]
fn find_time() {
    font_init();
    let root = root("text-find-time");
    for strokes in [0, 600] {
        let nb = book("Long", 500);
        let mut bytes = 0;
        for i in 0..500 {
            let lines: Vec<String> = (0..20).map(|k| format!("Line {k} of page {i}: the harbour wall was **finished** in the spring")).collect();
            let mut p = page_of(&lines.join("\n"));
            for s in 0..strokes {
                let mut prm = ToolParams::default();
                tool_params_default(TOOL_FINELINER, &mut prm);
                let mut st = stroke_new(TOOL_FINELINER, &prm, s);
                for k in 0..40 {
                    let (x, y) = (100.0 + (s % 30) as f32 * 55.0 + k as f32, 1200.0 + (s / 30) as f32 * 60.0 + (k % 7) as f32 * 4.0);
                    stroke_append(&mut st, &PenSample { x, y, pressure: 0.5, t_ms: k * 4, ..Default::default() }, DPI);
                }
                page_add(&mut p, st);
            }
            assert_eq!(store_save_page(&nb, i, &p), 0);
            let mut d = Vec::new();
            page_serialize(&p, &mut d);
            bytes += d.len();
        }
        let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0;
        let t = std::time::Instant::now();
        let mut r = TypedReader::new(&nb, None);
        while !r.done() {
            r.step(1000);
        }
        let read = ms(t);
        let t = std::time::Instant::now();
        let n: usize = r.counts(&words_fold("harbour")).iter().map(|c| c.2).sum();
        let search = ms(t);
        // (what a file said is remembered once it has not been written for a moment)
        std::thread::sleep(std::time::Duration::from_millis(2100));
        read_all(&nb, None);
        let t = std::time::Instant::now();
        read_all(&nb, None);
        eprintln!("500 pages of 20 lines, {strokes} strokes each ({} KB a page): read in {read:.1} ms, {n} places found in {search:.1} ms, asked again in {:.1} ms", bytes / 500 / 1024, ms(t));
        assert_eq!(n, 10_000);
    }
    let _ = std::fs::remove_dir_all(root);
}
