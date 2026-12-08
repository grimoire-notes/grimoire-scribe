// test_sec_limits.rs (2.4): what Grimoire reads from a file it may not have made is bounded before the work it
// bounds. A page past its caps (file size, strokes, points) or past its drawing budget (page_cost) opens as a
// placeholder, read-only, and its file stays as it is; the clipboard's links are capped before they are read; a
// Library card past its size is not read; the manifest and catalog readers refuse what nests too deep, runs too
// long or names a key twice; what a run stopped while opening is held back at the next start; and the PNG reader of
// the UI process hands back exactly the samples the worker's decoder does.
//
// Every hostile structure here is made in code as the test runs; no such file is kept in the tree.
use grimoire::prelude::*;
use std::path::PathBuf;

fn fresh_root(tag: &str) -> PathBuf {
    let root = PathBuf::from(std::env::var("GRIMOIRE_TEST_TMP").unwrap_or_else(|_| std::env::temp_dir().to_string_lossy().into_owned()))
        .join(format!("sec-limits-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(store_init(root.to_str().unwrap()), 0);
    store_set_device(300.0, 1860, 2480);
    root
}

/// A page file (version 1) written byte by byte: `strokes` of (tool, points), each point (x, y). Parameters are
/// zeros (the reader clamps them into range), pressure full, no tail.
fn qpg(strokes: &[(u8, Vec<(f32, f32)>)]) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(b"QPG1");
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&(PAPER_BLANK.0 as u16).to_le_bytes());
    d.extend_from_slice(&1860u32.to_le_bytes());
    d.extend_from_slice(&2480u32.to_le_bytes());
    d.extend_from_slice(&(strokes.len() as u32).to_le_bytes());
    for (tool, pts) in strokes {
        d.push(*tool);
        d.extend_from_slice(&[0, 0, 0]);
        d.extend_from_slice(&7u32.to_le_bytes());
        d.extend_from_slice(&vec![0u8; ToolParams::COUNT * 4]);
        d.extend_from_slice(&(pts.len() as u32).to_le_bytes());
        for (k, &(x, y)) in pts.iter().enumerate() {
            d.extend_from_slice(&x.to_le_bytes());
            d.extend_from_slice(&y.to_le_bytes());
            d.extend_from_slice(&u16::MAX.to_le_bytes());
            d.extend_from_slice(&0u16.to_le_bytes());
            d.extend_from_slice(&0u16.to_le_bytes());
            d.extend_from_slice(&(k as u32 * 8).to_le_bytes());
        }
    }
    d
}

fn parse(d: &[u8]) -> Box<Page> {
    let mut p = None;
    assert_eq!(page_deserialize_quiet(d, &mut p), 0, "the file reads (as a page or a placeholder)");
    p.unwrap()
}

fn heavy(p: &Page) -> bool {
    p.heavy && p.readonly && p.strokes.is_empty() && p.w == 1860 && p.h == 2480
}

#[test]
fn a_page_past_its_stroke_or_point_caps_is_a_placeholder() {
    fresh_root("caps");
    let dot = |n: usize| (TOOL_FINELINER.0 as u8, vec![(100.0f32, 100.0f32); n]);
    // strokes: at the cap it reads, one past it is a placeholder
    let at = parse(&qpg(&vec![(TOOL_FINELINER.0 as u8, Vec::new()); PAGE_STROKES_MAX]));
    assert!(!at.heavy && at.strokes.len() == PAGE_STROKES_MAX);
    assert!(heavy(&parse(&qpg(&vec![(TOOL_FINELINER.0 as u8, Vec::new()); PAGE_STROKES_MAX + 1]))));
    // points in one stroke
    let at = parse(&qpg(&[dot(PAGE_STROKE_POINTS_MAX)]));
    assert!(!at.heavy && at.strokes[0].pts.len() == PAGE_STROKE_POINTS_MAX);
    assert_eq!(at.strokes[0].pts.capacity(), PAGE_STROKE_POINTS_MAX, "exactly the points the file has are taken");
    assert!(heavy(&parse(&qpg(&[dot(PAGE_STROKE_POINTS_MAX + 1)]))));
    // points on the page
    let quarter = PAGE_POINTS_MAX / 4;
    let at = parse(&qpg(&[dot(quarter), dot(quarter), dot(quarter), dot(quarter)]));
    assert!(!at.heavy && at.strokes.iter().map(|s| s.pts.len()).sum::<usize>() == PAGE_POINTS_MAX);
    assert!(heavy(&parse(&qpg(&[dot(quarter), dot(quarter), dot(quarter), dot(quarter), dot(1)]))));
    // the caps are what the docs and the clipboard say
    assert_eq!(PAGE_STROKES_MAX, CLIP_MAX_STROKES);
}

/// A page whose drawing costs more than PAGE_COST_MAX: wide pencil strokes across the page, as many as it takes.
fn costly_page(over: bool) -> Box<Page> {
    let mut p = page_new(1860, 2480, PAPER_BLANK);
    let mut prm = ToolParams::default();
    tool_params_default(TOOL_PENCIL, &mut prm);
    (prm.size_min_mm, prm.size_max_mm) = (6.0, 6.0);
    let target = if over { PAGE_COST_MAX * 1.05 } else { PAGE_COST_MAX * 0.5 };
    let mut k = 0u32;
    while page_cost(&p, 300.0) < target {
        let mut s = stroke_new(TOOL_PENCIL, &prm, 11 + k);
        for j in 0..40u32 {
            let x = if j % 2 == 0 { 40.0 } else { 1820.0 };
            stroke_append(&mut s, &PenSample { x, y: 40.0 + ((j + k * 7) % 60) as f32 * 40.0, pressure: 1.0, t_ms: j * 8, ..Default::default() }, 300.0);
        }
        page_add(&mut p, s);
        k += 1;
    }
    p
}

#[test]
fn a_page_past_its_drawing_budget_is_a_placeholder_and_one_under_it_reads_whole() {
    fresh_root("cost");
    let mut d = Vec::new();
    let over = costly_page(true);
    assert_eq!(page_serialize(&over, &mut d), 0);
    let t = std::time::Instant::now();
    let back = parse(&d);
    assert!(heavy(&back), "past PAGE_COST_MAX: a placeholder, its strokes not held");
    eprintln!("  a page past the budget read as a placeholder in {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
    let under = costly_page(false);
    d.clear();
    assert_eq!(page_serialize(&under, &mut d), 0);
    let back = parse(&d);
    assert!(!back.heavy && !back.readonly && back.strokes.len() == under.strokes.len());
    // (the cost is a bound read from the strokes alone: the same for the page and what the file reads back as)
    assert_eq!(page_cost(&back, 300.0), page_cost(&under, 300.0));
}

#[test]
fn a_page_file_past_its_size_cap_is_never_read_and_never_written() {
    let _root = fresh_root("file");
    let mut nb = NotebookInfo::default();
    assert_eq!(store_create("Heavy", "", PAPER_BLANK, &mut nb), 0);
    let mut dir = String::new();
    assert_eq!(store_notebook_dir(nb.id.as_str(), &mut dir, 700), 0);
    let path = format!("{dir}/p{}.qpg", nb.page_ids[0]);
    // a header as a page's, then zeros past the cap
    let mut d = qpg(&[]);
    d.resize(PAGE_FILE_MAX + 1, 0);
    std::fs::write(&path, &d).unwrap();
    let mut p = None;
    assert_eq!(store_load_page(&nb, 0, 1860, 2480, &mut p), 0);
    let p = p.unwrap();
    assert!(heavy(&p));
    assert_eq!(store_save_page(&nb, 0, &p), 0);
    let mut q = None;
    assert_eq!(store_read_page(&nb, 0, &mut q), 0);
    assert!(q.is_some_and(|q| q.heavy));
    assert!(std::fs::read(&path).unwrap() == d, "the file stays as it is");
}

#[test]
fn the_clipboard_and_its_links_are_capped_before_they_are_read() {
    fresh_root("clip");
    // a heavy page is no clipboard
    let strokes = vec![(TOOL_FINELINER.0 as u8, Vec::new()); PAGE_STROKES_MAX + 1];
    assert!(clipboard_parse(&qpg(&strokes)).is_none());
    // links' text past CLIP_LINKS_TEXT_MAX: refused unread
    let mut g = Group { w: 200, h: 200, src_nb: "abc".into(), box_: Rect { x: 0, y: 0, w: 10, h: 10 }, ..Default::default() };
    let mut prm = ToolParams::default();
    tool_params_default(TOOL_FINELINER, &mut prm);
    let mut s = stroke_new(TOOL_FINELINER, &prm, 3);
    stroke_append(&mut s, &PenSample { x: 5.0, y: 5.0, pressure: 1.0, ..Default::default() }, 300.0);
    g.strokes.push(s);
    g.ink = 1;
    let bytes = clipboard_bytes(&g).unwrap();
    assert!(clipboard_parse(&bytes).is_some());
    let at = bytes.windows(4).rposition(|w| w == b"CLIP").unwrap();
    let mut chunk = bytes[at + 8..].to_vec();
    // (the chunk ends with the links' text length and the text, empty here)
    assert_eq!(&chunk[chunk.len() - 4..], &0u32.to_le_bytes());
    chunk.truncate(chunk.len() - 4);
    let text = "link.1=00000001,x\n".repeat(CLIP_LINKS_TEXT_MAX / 18 + 1);
    chunk.extend_from_slice(&(text.len() as u32).to_le_bytes());
    chunk.extend_from_slice(text.as_bytes());
    let mut big = bytes[..at].to_vec();
    big.extend_from_slice(b"CLIP");
    big.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
    big.extend_from_slice(&chunk);
    assert!(big.len() <= CLIP_MAX_BYTES);
    let t = std::time::Instant::now();
    assert!(clipboard_parse(&big).is_none());
    eprintln!("  links' text past the cap refused in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
}

#[test]
fn links_attach_in_one_pass_and_are_capped() {
    // more links than NAV_LINKS_MAX: none
    let many: String = (0..=NAV_LINKS_MAX).map(|i| format!("link.{}={:08x},a\n", i + 1, i + 1)).collect();
    assert!(nav_links_from_lines(&many).is_none());
    let at_cap: String = (0..NAV_LINKS_MAX).map(|i| format!("link.{}={:08x},a\n", i + 1, i + 1)).collect();
    assert_eq!(nav_links_from_lines(&at_cap).map(|v| v.len()), Some(NAV_LINKS_MAX as usize));
    // an area goes to the last link of its page and seed before it, as the search back from it did
    let two = "link.1=00000005,a\nlink.1=00000005,b\narea.1=00000005,1,2,30,40\n";
    let v = nav_links_from_lines(two).unwrap();
    assert!(!v[0].has_area && v[1].has_area && v[1].area == Rect { x: 1, y: 2, w: 30, h: 40 });
    // an area with no link before it does not read
    assert!(nav_links_from_lines("area.1=00000005,1,2,30,40\n").is_none());
}

#[test]
fn a_library_card_past_its_size_is_not_read() {
    fresh_root("thumb");
    let mut nb = NotebookInfo::default();
    assert_eq!(store_create("Cards", "", PAPER_BLANK, &mut nb), 0);
    let mut dir = String::new();
    assert_eq!(store_notebook_dir(nb.id.as_str(), &mut dir, 700), 0);
    let pgm = |w: usize, h: usize| {
        let mut d = format!("P5\n{w} {h}\n255\n").into_bytes();
        d.resize(d.len() + w * h, 200);
        d
    };
    std::fs::write(format!("{dir}/thumb.pgm"), pgm(1400, 1400)).unwrap();
    let mut c = Canvas::default();
    assert_eq!(store_load_thumb(nb.id.as_str(), &mut c), 0);
    assert_eq!((c.w, c.h), (1400, 1400));
    std::fs::write(format!("{dir}/thumb.pgm"), pgm(1500, 1500)).unwrap();
    assert!(1500 * 1500 > THUMB_PIXELS_MAX);
    assert_eq!(store_load_thumb(nb.id.as_str(), &mut c), -1);
    assert!(c.px.is_empty());
}

#[test]
fn what_a_run_stopped_while_opening_is_held_back_at_the_next_start() {
    use grimoire::opening::*;
    fresh_root("opening");
    let page = Opening::Page { nb: "nb1".into(), pid: 4 };
    let card = Opening::Card { nb: "nb2".into() };
    opening_start();
    assert!(!opening_held(&page));
    // opened whole: nothing held
    opening_mark(&page);
    opening_done();
    opening_forget();
    opening_start();
    assert!(!opening_held(&page));
    // the run stops while the page opens (the mark stays), and starts again
    opening_mark(&page);
    opening_forget();
    opening_start();
    assert!(opening_held(&page) && !opening_held(&card));
    // and so for a card; both held across another start
    opening_mark(&card);
    opening_forget();
    opening_start();
    opening_forget();
    opening_start();
    assert!(opening_held(&page) && opening_held(&card));
    // Open anyway lets it go, for good
    opening_release(&page);
    opening_forget();
    opening_start();
    assert!(!opening_held(&page) && opening_held(&card));
    // the files read strictly
    assert_eq!(opening_parse("page nb1 4"), Some(page.clone()));
    assert_eq!(opening_parse("page ../x 4"), None);
    assert_eq!(opening_parse("page nb1 4 5"), None);
    assert_eq!(opening_parse("card "), None);
    assert!(held_parse(b"grimoire-held 2\ncard nb2\n").is_none());
    let many: Vec<Opening> = (0..HELD_MAX + 4).map(|i| Opening::Card { nb: format!("n{i}") }).collect();
    assert_eq!(held_parse(held_text(&many).as_bytes()).map(|h| h.len()), Some(HELD_MAX));
}

// ---- the manifest and catalog readers ----

const MANIFEST: &str = include_str!("../../tests/fixtures/widgetcalc/packages/widgets/com.grimoire.calculator/package.yaml");

#[test]
fn manifests_that_nest_too_deep_run_too_long_or_name_a_key_twice_are_refused() {
    assert!(yaml_parse(MANIFEST).is_ok(), "a real manifest reads");
    let t = std::time::Instant::now();
    // inline lists: YAML_INLINE_DEPTH_MAX deep reads, one more does not; a whole manifest of brackets is refused fast
    let nest = |n: usize| format!("a: {}x{}\n", "[".repeat(n), "]".repeat(n));
    assert!(yaml_parse(&nest(YAML_INLINE_DEPTH_MAX)).is_ok());
    assert!(yaml_parse(&nest(YAML_INLINE_DEPTH_MAX + 1)).is_err());
    let brackets = format!("a: {}{}\n", "[".repeat(2000), "]".repeat(2000));
    assert!(yaml_parse(&brackets).is_err());
    // blocks by indentation
    let blocks = |n: usize| (0..n).map(|i| format!("{}k{i}:\n", " ".repeat(i))).collect::<String>() + &format!("{}v: 1\n", " ".repeat(n));
    assert!(yaml_parse(&blocks(YAML_DEPTH_MAX - 1)).is_ok());
    assert!(yaml_parse(&blocks(YAML_DEPTH_MAX + 1)).is_err());
    let deep = (0..20000).map(|i| format!("{}k:\n", " ".repeat(i % 4000))).collect::<String>();
    assert!(yaml_parse(&deep).is_err());
    // a line past YAML_LINE_MAX
    assert!(yaml_parse(&format!("a: {}\n", "x".repeat(YAML_LINE_MAX - 3))).is_ok());
    assert!(yaml_parse(&format!("a: {}\n", "x".repeat(YAML_LINE_MAX))).is_err());
    // keys and items past YAML_NODES_MAX
    let keys = |n: usize| (0..n).map(|i| format!("k{i}: v\n")).collect::<String>();
    assert!(yaml_parse(&keys(YAML_NODES_MAX)).is_ok());
    assert!(yaml_parse(&keys(YAML_NODES_MAX + 1)).is_err());
    let items = format!("a: [{}]\n", vec!["1"; YAML_NODES_MAX + 1].join(","));
    assert!(yaml_parse(&items).is_err());
    eprintln!("  hostile manifests refused in {:.0} ms all told", t.elapsed().as_secs_f64() * 1000.0);
    // a key given twice, at the top, in a block and in a sequence item
    assert!(yaml_parse("name: A\nname: B\n").is_err());
    assert!(yaml_parse("spec:\n  entry: a\n  entry: b\n").is_err());
    assert!(yaml_parse("settings:\n  - key: a\n    key: b\n").is_err());
    assert!(yaml_parse("settings:\n  - key: a\n  - key: b\n").is_ok(), "the same key in two items is no repeat");
    let twice = MANIFEST.replace("license: MIT\n", "license: MIT\ncapabilities: [editor:overlay]\n");
    assert!(widget_package_parse(&twice).is_err());
}

#[test]
fn a_package_says_who_it_is_in_characters_that_are_seen() {
    assert!(widget_package_parse(MANIFEST).is_ok());
    for bad in ["Calc\u{202e}rotaluclaC", "Calc\u{200b}", "Calc\u{7}", "Calc\u{feff}"] {
        let m = MANIFEST.replace("name: Calculator", &format!("name: \"{bad}\""));
        assert!(widget_package_parse(&m).is_err() || widget_package_validate(&widget_package_parse(&m).unwrap(), 1860, 2480).is_err(), "{bad:?}");
        let m = MANIFEST.replace("author: Nebuff", &format!("author: \"{bad}\""));
        assert!(widget_package_parse(&m).is_err() || widget_package_validate(&widget_package_parse(&m).unwrap(), 1860, 2480).is_err(), "{bad:?}");
    }
    assert!(identity_text_ok("Calculatrice à l'école") && identity_text_ok("計算機"));
}

#[test]
fn json_that_names_a_key_twice_is_refused() {
    let keys = |text: &str| {
        let mut toks = vec![JsonTok::default(); 64];
        let n = json_parse(text.as_bytes(), &mut toks);
        assert!(n > 0, "{text}");
        json_keys_unique(text.as_bytes(), &toks[..n as usize])
    };
    assert!(keys(r#"{"a":1,"b":{"a":2},"c":[{"a":1},{"a":2}]}"#));
    assert!(!keys(r#"{"a":1,"a":2}"#));
    assert!(!keys(r#"{"a":1,"\u0061":2}"#));
    assert!(!keys(r#"{"x":{"b":1,"b":1}}"#));
    assert!(!keys(r#"[{"k":[{"z":0,"z":0}]}]"#));
    assert!(store_index_parse(br#"{"version":1,"version":2,"packages":[]}"#, "https://example.com/").is_err());
}

// ---- the PNG reader ----

/// A PNG of the given colour type and depth, w x h, from samples made up here (each sample spread over its range,
/// so every bit of it counts), with a palette and a transparency chunk when asked.
fn png_of(w: u32, h: u32, color: png::ColorType, depth: png::BitDepth, trns: bool) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(color);
        e.set_depth(depth);
        let bits = depth as u32;
        if color == png::ColorType::Indexed {
            let n = 1usize << bits;
            e.set_palette((0..n * 3).map(|i| (i * 37 % 256) as u8).collect::<Vec<u8>>());
            if trns {
                e.set_trns((0..n / 2).map(|i| (i * 61 % 256) as u8).collect::<Vec<u8>>());
            }
        } else if trns {
            // (a colour key: the value of the first sample of the first pixel, each channel, 16 bits each)
            let ch = if color == png::ColorType::Rgb { 3 } else { 1 };
            let key: Vec<u8> = (0..ch).flat_map(|_| if bits == 16 { [0x12u8, 0x34] } else { [0u8, 3] }).collect();
            e.set_trns(key);
        }
        let mut wr = e.write_header().unwrap();
        let ch = match color {
            png::ColorType::Grayscale | png::ColorType::Indexed => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
        };
        let row_bits = w as usize * ch * bits as usize;
        let row = row_bits.div_ceil(8);
        let mut data = vec![0u8; row * h as usize];
        let mut seed = 0x9e37_79b9u32;
        for (i, b) in data.iter_mut().enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *b = (seed >> 24) as u8 ^ (i as u8);
        }
        if trns && color != png::ColorType::Indexed {
            // (the first pixel is the key, so some pixels are see-through)
            let bytes = if bits == 16 { vec![0x12, 0x34].repeat(ch) } else if bits == 8 { vec![3u8; ch] } else { vec![] };
            data[..bytes.len()].copy_from_slice(&bytes);
        }
        wr.write_image_data(&data).unwrap();
    }
    out
}

fn crc32(d: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// An interlaced (Adam7) PNG of 8- or 16-bit samples, written by hand (the encoder writes no interlaced file): its
/// data in stored deflate blocks, each row unfiltered.
fn png_interlaced(w: usize, h: usize, color: u8, ch: usize, depth: u8) -> Vec<u8> {
    let bps = depth as usize / 8;
    let px = |x: usize, y: usize, k: usize| ((x * 31 + y * 17 + k * 101) % 251) as u8;
    let mut raw = Vec::new();
    for (x0, y0, dx, dy) in [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)] {
        if x0 >= w || y0 >= h {
            continue;
        }
        for y in (y0..h).step_by(dy) {
            raw.push(0);
            for x in (x0..w).step_by(dx) {
                for k in 0..ch * bps {
                    raw.push(px(x, y, k));
                }
            }
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    let mut chunk = |ty: &[u8], d: &[u8]| {
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut body = ty.to_vec();
        body.extend_from_slice(d);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[depth, color, 0, 0, 1]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn every_png() -> Vec<(String, Vec<u8>)> {
    use png::{BitDepth as D, ColorType as C};
    let mut v = Vec::new();
    let mut add = |c: C, d: D, t: bool| v.push((format!("{c:?} {d:?}{}", if t { " tRNS" } else { "" }), png_of(37, 23, c, d, t)));
    for d in [D::One, D::Two, D::Four, D::Eight, D::Sixteen] {
        add(C::Grayscale, d, false);
    }
    for d in [D::Eight, D::Sixteen] {
        add(C::Grayscale, d, true);
        add(C::GrayscaleAlpha, d, false);
        add(C::Rgb, d, false);
        add(C::Rgb, d, true);
        add(C::Rgba, d, false);
    }
    for d in [D::One, D::Two, D::Four, D::Eight] {
        add(C::Indexed, d, false);
        add(C::Indexed, d, true);
    }
    v.push(("interlaced gray 8".into(), png_interlaced(37, 23, 0, 1, 8)));
    v.push(("interlaced RGB 8".into(), png_interlaced(37, 23, 2, 3, 8)));
    v.push(("interlaced RGBA 16".into(), png_interlaced(5, 3, 6, 4, 16)));
    v
}

#[test]
fn the_png_reader_gives_the_workers_samples_for_every_kind_of_png() {
    for (what, data) in every_png() {
        let mut a = BgPicture::default();
        let mut b = BgPicture::default();
        let mut why: &'static str = "";
        assert_eq!(bgimage_decode(&data, &mut a, &mut why), 0, "{what}: the worker's decoder");
        assert_eq!(bgimage_decode_png(&data, 96 << 20, &mut b, &mut why), 0, "{what}: {why}");
        assert!((a.w, a.h, a.ch) == (b.w, b.h, b.ch) && a.px == b.px, "{what}: the same picture");
        // one channel, as the sleep picture is read
        let (mut x, mut y, mut n) = (0, 0, 0);
        // SAFETY: stb reads the slice and writes the three ints; the pixels it returns are freed below.
        let stb = unsafe {
            let p = grimoire::ffi_stb::stbi_load_from_memory(data.as_ptr(), data.len() as libc::c_int, &mut x, &mut y, &mut n, 1);
            assert!(!p.is_null(), "{what}");
            let v = std::slice::from_raw_parts(p, (x * y) as usize).to_vec();
            grimoire::ffi_stb::stbi_image_free(p as *mut libc::c_void);
            v
        };
        let (gray, gw, gh) = grimoire::pngread::pngread_gray(&data, 64 << 20).unwrap();
        assert!((gw, gh) == (x, y) && gray == stb, "{what}: the same gray");
        let (mut w, mut h) = (0, 0);
        assert_eq!(bgimage_check_png(&data, &mut w, &mut h, &mut why), 0);
        assert_eq!((w, h), (a.w, a.h), "{what}");
        let (mut w1, mut h1, mut why1) = (0, 0, "");
        assert_eq!(bgimage_check(&data, data.len(), &mut w1, &mut h1, &mut why1), 0);
    }
}

// Every PNG of the tree's fixtures and screenshots (templates, KOReader's pages, pictures a test refuses on purpose):
// each the worker's decoder reads, this reader reads to the same picture.
#[test]
fn the_png_reader_reads_every_png_of_the_tree_as_the_worker_does() {
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
                out.push(p);
            }
        }
    }
    let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for d in ["tests/fixtures", "rust/tests/fixtures", "docs"] {
        walk(&top.join(d), &mut files);
    }
    assert!(files.len() >= 100, "the tree's PNGs are found ({})", files.len());
    let (mut same, mut refused) = (0, 0);
    for f in &files {
        let data = std::fs::read(f).unwrap();
        // the check takes or refuses it as the worker's check does, in the same words
        let (mut w1, mut h1, mut w2, mut h2) = (-1, -1, -1, -1);
        let (mut why1, mut why2): (&'static str, &'static str) = ("", "");
        let r1 = bgimage_check(&data, data.len(), &mut w1, &mut h1, &mut why1);
        let r2 = bgimage_check_png(&data, &mut w2, &mut h2, &mut why2);
        if data.starts_with(&[0x89, b'P', b'N', b'G']) {
            assert_eq!((r1, w1, h1, why1), (r2, w2, h2, why2), "{}: the same check", f.display());
        }
        let (mut a, mut b) = (BgPicture::default(), BgPicture::default());
        let mut why: &'static str = "";
        if bgimage_decode(&data, &mut a, &mut why) != 0 {
            refused += 1;
            continue;
        }
        assert_eq!(bgimage_decode_png(&data, 256 << 20, &mut b, &mut why), 0, "{}: {why}", f.display());
        assert!((a.w, a.h, a.ch) == (b.w, b.h, b.ch) && a.px == b.px, "{}: the same picture", f.display());
        same += 1;
    }
    eprintln!("  {same} PNGs read the same, {refused} refused by the worker's decoder");
}

#[test]
fn the_png_reader_refuses_cut_short_damaged_and_oversized_files() {
    let good = png_of(64, 48, png::ColorType::Rgb, png::BitDepth::Eight, false);
    let mut p = BgPicture::default();
    let mut why: &'static str = "";
    // cut short anywhere: refused, never a part of the picture (a cut past its picture data, in the closing
    // chunks, still holds the whole picture, and gives it)
    let mut whole = BgPicture::default();
    assert_eq!(bgimage_decode_png(&good, 96 << 20, &mut whole, &mut why), 0);
    let mut refused = 0;
    for cut in 0..good.len() {
        if bgimage_decode_png(&good[..cut], 96 << 20, &mut p, &mut why) != 0 {
            assert!(p.px.is_empty(), "cut at {cut}");
            refused += 1;
        } else {
            assert!(p.px == whole.px && cut + 32 > good.len(), "cut at {cut}: the whole picture, from its closing bytes only");
        }
    }
    assert!(refused + 32 > good.len());
    // garbage after a PNG's signature, and garbage alone
    let mut seed = 7u32;
    for n in [8usize, 33, 100, 4096] {
        let mut d = good[..8].to_vec();
        d.extend((0..n).map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u8
        }));
        assert_ne!(bgimage_decode_png(&d, 96 << 20, &mut p, &mut why), 0);
        assert_ne!(bgimage_decode_png(&d[8..], 96 << 20, &mut p, &mut why), 0);
        assert!(grimoire::pngread::pngread_gray(&d, 1 << 20).is_err());
    }
    // a header past the side or the pixel limit: refused from the header alone
    let mut wide = good.clone();
    wide[16..20].copy_from_slice(&9000u32.to_be_bytes());
    assert!(grimoire::pngread::pngread_head(&wide).is_none());
    let mut big = good.clone();
    big[16..20].copy_from_slice(&8000u32.to_be_bytes());
    big[20..24].copy_from_slice(&8000u32.to_be_bytes());
    assert!(grimoire::pngread::pngread_head(&big).is_none());
    // within the limits but past the budget given: refused before anything is decoded
    assert_ne!(bgimage_decode_png(&good, 4096, &mut p, &mut why), 0);
    // what the UI process draws a notebook's picture with is that reader (and no picture it took stops opening)
    assert_eq!(bgimage_decode_png(&good, 96 << 20, &mut p, &mut why), 0);
    assert_eq!((p.w, p.h, p.ch), (64, 48, 3));
}
