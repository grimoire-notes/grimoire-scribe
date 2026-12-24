// Not a port of a C test: typed text in the notebook's PDF (pdftext.rs, docs/DESIGN.md "Typed text in the PDF", issue
// #405). The words are read back with the reader the PDF import uses, each where the page shows it.
//
// - A notebook where nothing is typed has the PDF it always had, down to its objects' text.
// - What is typed is there as it is read, invisible, word by word at its place, in any alphabet, the web addresses links.
// - The page-stream cache makes the same bytes, with the page's typed text of now.
// - The file for other readers (ignored: GRIMOIRE_PDF_OUT=<folder>): pdftotext and others over it.
use grimoire::prelude::*;
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, TransformExt,
};
use hayro::kurbo::{BezPath, Point as KPoint, Rect as KRect};

const DPI: f32 = 300.0;

fn mm(v: f32) -> i32 {
    (v * DPI / 25.4 * T16 as f32).round() as i32
}

/// A letter read back: what it is, where it starts (points from the page's top left), how wide it is.
#[derive(Clone, Debug)]
struct Letter {
    s: String,
    x: f64,
    y: f64,
    w: f64,
}

#[derive(Default)]
struct Reader {
    letters: Vec<Letter>,
    seen: usize,
    pictures: usize,
}

impl<'a> Device<'a> for Reader {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {
        self.seen += 1;
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        if !matches!(mode, DrawMode::Invisible) {
            self.seen += 1;
        }
        for g in run.glyphs() {
            let Glyph::Outline(o) = &**g else { panic!("a font of shapes") };
            assert!(o.outline().elements().is_empty(), "a letter with a shape");
            let t = props.transform * g.transform();
            let (a, b) = (t * KPoint::ZERO, t * KPoint::new(o.advance_width().unwrap() as f64, 0.0));
            let s = match g.as_unicode() {
                Some(hayro::hayro_interpret::hayro_cmap::BfString::Char(c)) => c.to_string(),
                Some(hayro::hayro_interpret::hayro_cmap::BfString::String(s)) => s,
                None => "?".to_string(),
            };
            self.letters.push(Letter { s, x: a.x, y: a.y, w: b.x - a.x });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.pictures += 1;
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// What page i of a PDF says.
fn read(pdf: &[u8], i: usize) -> Reader {
    let pdf = Pdf::new(pdf.to_vec()).expect("a PDF");
    let page = &pdf.pages()[i];
    let (w, h) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let mut cx = Context::new(page.initial_transform(true).to_kurbo(), KRect::new(0.0, 0.0, w as f64, h as f64), &cache, page.xref(), InterpreterSettings::default());
    let mut r = Reader::default();
    interpret_page(page, &mut cx, &mut r);
    r
}

fn words(r: &Reader) -> String {
    r.letters.iter().map(|l| l.s.as_str()).collect()
}

fn book(name: &str, pages: &[&[(f32, f32, f32, &str)]]) -> NotebookInfo {
    let mut nb = NotebookInfo::default();
    assert_eq!(store_create(name, "", PAPER_BLANK, &mut nb), 0);
    for (i, boxes) in pages.iter().enumerate() {
        if i > 0 {
            assert_eq!(store_add_page(&mut nb, i as i32, PAPER_BLANK), 0);
        }
        let mut p = page_new(1860, 2480, PAPER_BLANK);
        for &(x, y, w, text) in *boxes {
            page_text_set(&mut p, TextBox { x: mm(x), y: mm(y), w: mm(w), size: mm(4.2) as u32, text: text.to_string(), ..Default::default() }, DPI).unwrap();
        }
        assert_eq!(store_save_page(&nb, i as i32, &p), 0);
    }
    let mut b = NotebookInfo::default();
    assert_eq!(store_load_info(nb.id.as_str(), &mut b), 0);
    b
}

fn pdf_of(nb: &NotebookInfo, mode: PdfCacheMode) -> Vec<u8> {
    let mut b = Buf::default();
    assert_eq!(export_notebook_pdf_to(nb, DPI, &mut BufSink(&mut b), mode, None), 0);
    b.data
}

/// The PDF as text without what its streams hold.
fn bones(pdf: &[u8]) -> String {
    let (mut out, mut at) = (Vec::new(), 0);
    let find = |from: usize, w: &[u8]| pdf[from..].windows(w.len()).position(|x| x == w).map(|i| from + i);
    while let Some(i) = find(at, b"/FlateDecode") {
        let s = find(i, b"stream\n").unwrap() + 7;
        let len: usize = String::from_utf8_lossy(&pdf[i..s]).split("/Length ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        out.extend_from_slice(&pdf[at..s]);
        at = s + len;
    }
    out.extend_from_slice(&pdf[at..]);
    out.iter().map(|&c| if c.is_ascii() { c as char } else { '.' }).collect()
}

fn a_notebook_without_typed_text_has_the_pdf_it_had() {
    let nb = book("Plain", &[&[], &[]]);
    let pdf = pdf_of(&nb, PdfCacheMode::Off);
    let b = bones(&pdf);
    let body = b.split("xref\n").next().unwrap();
    let len = |n: usize| body.split("/FlateDecode /Length ").nth(n).unwrap().split(' ').next().unwrap().to_string();
    let page = |n: i32| format!("{n} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 446.40 595.20] /Contents {} 0 R /Resources << /XObject << /Im0 {} 0 R >> >> >>\nendobj\n{} 0 obj\n<< /Length 42 >>\nstream\nq 446.40 0 0 595.20 0 0 cm /Im0 Do Q\n\nendstream\nendobj\n", n + 1, n + 2, n + 1);
    let image = |n: i32, l: String| format!("{n} 0 obj\n<< /Type /XObject /Subtype /Image /Width 1860 /Height 2480 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {l} >>\nstream\n\nendstream\nendobj\n");
    let want = format!(
        "%PDF-1.4\n%....\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 2 /Kids [ 4 0 R 7 0 R ] >>\nendobj\n3 0 obj\n<< /Title <FEFF0050006C00610069006E> /Creator (Grimoire {GRIMOIRE_VERSION}) /Producer (Grimoire) >>\nendobj\n{}{}{}{}",
        page(4),
        image(6, len(1)),
        page(7),
        image(9, len(2))
    )
    .replace("/Length 42", &format!("/Length {}", "q 446.40 0 0 595.20 0 0 cm /Im0 Do Q\n".len()));
    assert_eq!(body, want);
    assert!(read(&pdf, 0).letters.is_empty() && read(&pdf, 0).pictures == 1);
}

const LONG: &str = "The harbour lay quiet under a **thin** fog, and the boats that had come in with the last tide were still wet; nobody was about.";

fn what_is_typed_is_found_where_it_stands() {
    let nb = book(
        "Typed",
        &[
            &[],
            &[
                (20.0, 60.0, 60.0, "- [x] sails\n- [ ] ropes\n- oars\n12. knots"),
                (20.0, 20.0, 90.0, &format!("# The pier\n{LONG}\nsee [the tables](https://tides.example/a_(b)) or [[Waves]]\n`code  here`\n```\nin\ta fence\n```\n---")),
            ],
            &[(20.0, 20.0, 90.0, "Gr\u{fc}\u{df}e, \u{f1}and\u{fa}, \u{3a9}\u{3b4}\u{3cc}\u{3c2}, \u{6f22}\u{5b57}, \u{1f980}")],
        ],
    );
    let pdf = pdf_of(&nb, PdfCacheMode::Off);
    assert!(read(&pdf, 0).letters.is_empty());
    let r = read(&pdf, 1);
    assert_eq!((r.seen, r.pictures), (0, 1), "nothing but the picture is seen");
    assert_eq!(
        words(&r),
        "The pierThe harbour lay quiet under a thin fog, and the boats that had come in with the last tide were still wet; nobody was about.\
         see the tables or Wavescode  herein a fence\u{2611} sails\u{2610} ropes\u{2022} oars12. knots"
    );
    let three = read(&pdf, 2);
    assert_eq!(words(&three), "Gr\u{fc}\u{df}e, \u{f1}and\u{fa}, \u{3a9}\u{3b4}\u{3cc}\u{3c2}, \u{6f22}\u{5b57}, \u{1f980}");
    // each word where the page has it
    let mut p: Option<Box<Page>> = None;
    assert_eq!(store_read_page(&nb, 1, &mut p), 0);
    let p = p.unwrap();
    let all = words(&r);
    let s = 72.0 / DPI as f64;
    let mut looked = 0;
    for b in page_text(&p) {
        let l = page_text_layout(&p, b.id, DPI).unwrap();
        for w in ["pier", "harbour", "thin", "nobody", "tables", "Waves", "sails", "knots"] {
            let Some(at) = b.text.find(w) else { continue };
            let want = l.rects(at, at + w.len())[0];
            let from = all[..all.find(w).unwrap()].chars().count();
            let got = &r.letters[from..from + w.chars().count()];
            let (x0, x1) = (got[0].x, got.last().map(|l| l.x + l.w).unwrap());
            let (y, tall) = (got[0].y, want.h as f64 * s);
            assert!((x0 - want.x as f64 * s).abs() < 0.3, "{w} starts at {x0}, drawn at {}", want.x as f64 * s);
            assert!((x1 - (want.x + want.w) as f64 * s).abs() < 0.3, "{w} ends at {x1}, drawn to {}", (want.x + want.w) as f64 * s);
            assert!(y > want.y as f64 * s && y < want.y as f64 * s + tall, "{w}'s baseline is at {y}, drawn in {want:?}");
            looked += 1;
        }
    }
    assert_eq!(looked, 8);
    // the web address is a link of the page, its brackets written for a PDF; the note's name is none
    let b = bones(&pdf);
    assert_eq!(b.matches("/S /URI /URI (https://tides.example/a_\\(b\\))").count(), 1);
    assert_eq!(b.matches("/Subtype /Link").count(), 1);
    // one font for all of it, on the pages that have any
    assert_eq!((b.matches("/Subtype /Type0").count(), b.matches("/Font <<").count(), b.matches("/FontFile2").count()), (1, 2, 1));
}

fn a_web_link_brought_back() {
    // (what the PDF import takes of it is what was typed)
    let nb = book("Webs", &[&[(20.0, 20.0, 120.0, "[a](http://a.example/x\u{e4}y) [b](mailto:b@b.example) [c](ftp://c.example) [d](grimoire:n:x:p1) https://e.example/e")]]);
    let b = bones(&pdf_of(&nb, PdfCacheMode::Off));
    let got: Vec<&str> = b.split("/URI (").skip(1).map(|t| t.split(')').next().unwrap()).collect();
    assert_eq!(got, ["http://a.example/x%C3%A4y", "mailto:b@b.example", "https://e.example/e"]);
}

fn the_cache_changes_nothing() {
    let nb = book("Kept", &[&[(20.0, 20.0, 90.0, "one [w](https://a.example)")], &[], &[(20.0, 20.0, 90.0, "three")]]);
    let want = pdf_of(&nb, PdfCacheMode::Off);
    assert_eq!(pdf_of(&nb, PdfCacheMode::ReadWrite), want);
    let before = pdf_pages_rendered();
    assert_eq!(pdf_of(&nb, PdfCacheMode::Read), want, "from the cache");
    assert_eq!(pdf_pages_rendered(), before, "no page is drawn again");
}

fn a_long_list_of_letters() {
    // more letters than one part of the font's table takes, each itself again
    let text: String = (0x4e00..0x4e00 + 250).filter_map(char::from_u32).collect();
    let nb = book("Letters", &[&[(20.0, 20.0, 100.0, &text)]]);
    assert_eq!(words(&read(&pdf_of(&nb, PdfCacheMode::Off), 0)), text);
}

#[test]
fn test_pdftext() {
    let root = std::path::PathBuf::from(std::env::var("GRIMOIRE_TEST_TMP").unwrap_or_else(|_| std::env::temp_dir().to_string_lossy().into_owned()))
        .join(format!("pdftext-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(store_init(root.to_str().unwrap()), 0);
    store_set_device(DPI, 1860, 2480);
    a_notebook_without_typed_text_has_the_pdf_it_had();
    what_is_typed_is_found_where_it_stands();
    a_web_link_brought_back();
    the_cache_changes_nothing();
    a_long_list_of_letters();
    if let Ok(out) = std::env::var("GRIMOIRE_PDF_OUT") {
        let nb = book("Look", &[&[(20.0, 20.0, 90.0, &format!("# The pier\n{LONG}\n- [x] sails\n- oars\n[the tables](https://tides.example) gr\u{fc}n \u{6f22}\u{5b57} \u{1f980}")), (20.0, 90.0, 40.0, LONG)], &[], &[(20.0, 20.0, 60.0, "third page")]]);
        std::fs::write(std::path::Path::new(&out).join("typed.pdf"), pdf_of(&nb, PdfCacheMode::Off)).unwrap();
    }
    let _ = std::fs::remove_dir_all(&root);
}
