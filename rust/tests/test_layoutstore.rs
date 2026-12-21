// test_layoutstore.rs: where Custom layouts live (#493; layoutstore.rs and layoutpresets.rs): the page's `lout` chunk
// beside other chunks, compaction of layout pages, content-keyed claims in a notebook's layouts/, how a page finds its
// layout, a notebook started on a layout, Copy to notebook carrying layouts across, the raw zip's files, the owner's
// library (My layouts) with the last layout and the draft, and the presets.
#![allow(clippy::needless_range_loop)]
use grimoire::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;

const DPI: f32 = 300.0;
const W: i32 = 1860;
const H: i32 = 2480;

fn fresh_root(tag: &str) -> PathBuf {
    let root = PathBuf::from(std::env::var("GRIMOIRE_TEST_TMP").unwrap_or_else(|_| std::env::temp_dir().to_string_lossy().into_owned()))
        .join(format!("layoutstore-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(store_init(root.to_str().unwrap()), 0);
    store_set_device(DPI, W, H);
    root
}

fn parse(t: &str) -> LytDoc {
    match lyt_parse(t.as_bytes()) {
        Ok(d) => d,
        Err(e) => panic!("{e:?} for\n{t}"),
    }
}

/// Two small layouts that differ.
fn doc_a() -> LytDoc {
    parse("grimoire-layout 1\nname=A\nroot=1\nn.1=down\nn.1.kids=2,3\nn.1.sizes=1200,*1\nn.2=heading\nn.2.text={date}\nn.3=paper\nn.3.kind=10\n")
}
fn doc_b() -> LytDoc {
    parse("grimoire-layout 1\nname=B\nroot=1\nn.1=across\nn.1.kids=2,3\nn.2=checklist\nn.3=paper\nn.3.kind=5\n")
}
/// A one-heading layout whose text is `t` (the collision search's parameter).
fn heading_doc(t: &str) -> LytDoc {
    LytDoc {
        major: 1,
        head: Vec::new(),
        root: 1,
        nodes: vec![LytNode { id: 1, word: "heading".into(), params: vec![("text".into(), t.into())], ..Default::default() }],
    }
}

/// The paper a page draws (page_paper_render, whole page): what compaction and copies must keep (integration, #493).
fn paper_px(p: &Page) -> Vec<u8> {
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, W, H), 0);
    page_paper_render(&mut c, p, Rect::new(0, 0, W, H), DPI);
    let px = c.px.clone();
    canvas_free(&mut c);
    px
}
/// How many of its pixels are not white (a layout that draws nothing would be 0).
fn inked(px: &[u8]) -> usize {
    px.iter().filter(|&&v| v != 255).count()
}

fn vars(pairs: &[(&str, &str)]) -> LytVars {
    let mut v = LytVars::default();
    for (k, x) in pairs {
        v.set(k, x);
    }
    v
}

fn dir_of(nb: &NotebookInfo) -> String {
    let mut d = String::new();
    assert_eq!(store_notebook_dir(nb.id.as_str(), &mut d, 700), 0);
    d
}
fn layouts_of(nb: &NotebookInfo) -> String {
    format!("{}/layouts", dir_of(nb))
}
fn layout_files(dir: &str) -> Vec<String> {
    let mut v: Vec<String> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".layout")).collect(),
        Err(_) => Vec::new(),
    };
    v.sort();
    v
}
fn listing(dir: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}
fn page_file(nb: &NotebookInfo, pid: u32) -> String {
    format!("{}/p{pid}.qpg", dir_of(nb))
}

fn notebook(name: &str) -> NotebookInfo {
    let mut nb = NotebookInfo::default();
    assert_eq!(store_create_oriented(name, "", PAPER_MEDIUM, false, &mut nb), 0);
    nb
}
fn load(nb: &NotebookInfo, index: i32) -> Box<Page> {
    let mut p = None;
    assert_eq!(store_load_page(nb, index, W, H, &mut p), 0);
    p.unwrap()
}

// A chunk as bytes: tag, length, data.
fn raw_chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = tag.to_vec();
    v.extend_from_slice(&(data.len() as u32).to_le_bytes());
    v.extend_from_slice(data);
    v
}
// `lout` data as version `ver` lays it out (with `rest` after the bindings).
fn lout_data(ver: u8, id: u32, key: u64, doc: &[u8], vars: &[u8], rest: &[u8]) -> Vec<u8> {
    let mut d = vec![ver, 0, 0, 0];
    d.extend_from_slice(&id.to_le_bytes());
    d.extend_from_slice(&key.to_le_bytes());
    d.extend_from_slice(&(doc.len() as u32).to_le_bytes());
    d.extend_from_slice(doc);
    d.extend_from_slice(&(vars.len() as u32).to_le_bytes());
    d.extend_from_slice(vars);
    d.extend_from_slice(rest);
    d
}
fn chunk_of(id: u32, doc: &LytDoc, v: &str) -> LytChunk {
    LytChunk { id, key: lyt_key(doc), doc: lyt_write(doc).into_bytes(), vars: v.as_bytes().to_vec() }
}

fn line(t: ToolKind, x0: f32, y0: f32, x1: f32, y1: f32, p: f32, seed: u32) -> Box<Stroke> {
    let mut prm = ToolParams::default();
    tool_params_default(t, &mut prm);
    let mut s = stroke_new(t, &prm, seed);
    let steps = ((x1 - x0).hypot(y1 - y0) / 10.0) as i32 + 1;
    for i in 0..=steps {
        let f = (i as f32) / (steps as f32);
        let q = PenSample { x: x0 + (x1 - x0) * f, y: y0 + (y1 - y0) * f, pressure: p, tilt_x: 0.0, tilt_y: 0.0, t_ms: (i as u32) * 7 };
        stroke_append(&mut s, &q, DPI);
    }
    s
}
// The precise eraser's round tip along a line.
fn rubber(x0: f32, y0: f32, x1: f32, y1: f32, hash: u32) -> Box<Stroke> {
    let mut s = line(TOOL_ERASER, x0, y0, x1, y1, 1.0, 0);
    s.seed = erase_seed(TOOL_ERASER, hash);
    s
}

// ---- the chunk ----

// `lout` set, read and taken out beside a `layr` chunk and an unknown safe chunk: every other byte stays, in order;
// a replaced chunk keeps its place and the reserved bytes after its bindings; a chunk cut short, longer than
// LYT_CHUNK_MAX or of another version reads as none and the tail is untouched; a chunk that would pass the cap is
// refused; a page written and read back keeps it.
#[test]
fn the_chunk_beside_other_chunks() {
    let a = doc_a();
    let layr = raw_chunk(b"layr", &[1, 0, 1, 3, 0, 255, 2, b'h', b'i']);
    let note = raw_chunk(b"note", b"abc");
    let mut tail = [layr.clone(), note.clone()].concat();
    assert_eq!(lyt_chunk_get(&tail), None);
    let ch = chunk_of(7, &a, "date=2027-01-04\n");
    assert!(lyt_chunk_set(&mut tail, &ch));
    assert_eq!(&tail[..layr.len() + note.len()], &[layr.clone(), note.clone()].concat()[..], "appended after the others");
    assert_eq!(lyt_chunk_get(&tail), Some(ch.clone()));
    // In the middle: replaced in place, the others byte for byte.
    let mut mid = [layr.clone(), raw_chunk(b"lout", &lout_data(1, 3, 9, b"x", b"", b"RESERVED")), note.clone()].concat();
    assert!(lyt_chunk_set(&mut mid, &ch));
    assert!(mid.starts_with(&layr) && mid.ends_with(&note));
    assert_eq!(lyt_chunk_get(&mid), Some(ch.clone()));
    let lout = &mid[layr.len()..mid.len() - note.len()];
    assert!(lout.ends_with(b"RESERVED"), "the reserved bytes after the bindings are kept");
    let b = chunk_of(8, &doc_b(), "");
    assert!(lyt_chunk_set(&mut mid, &b));
    assert_eq!(lyt_chunk_get(&mid), Some(b.clone()));
    assert!(mid.starts_with(&layr) && mid.ends_with(&note));
    lyt_chunk_remove(&mut mid);
    assert_eq!(mid, [layr.clone(), note.clone()].concat());
    lyt_chunk_remove(&mut mid);
    assert_eq!(mid, [layr.clone(), note.clone()].concat());
    // Only the first `lout` counts; remove takes both.
    let mut two = [raw_chunk(b"lout", &lout_data(1, 1, 2, b"d1", b"", b"")), raw_chunk(b"lout", &lout_data(1, 5, 6, b"d2", b"", b""))].concat();
    assert_eq!(lyt_chunk_get(&two).map(|c| c.id), Some(1));
    lyt_chunk_remove(&mut two);
    assert!(two.is_empty());

    // Cut short, too long, another version: none, the tail as it was.
    let good = lout_data(1, 7, 1, b"doc", b"v=1\n", b"");
    let mut cut = raw_chunk(b"lout", &good);
    cut.truncate(cut.len() - 1);
    let mut inner = good.clone();
    inner[16..20].copy_from_slice(&1000u32.to_le_bytes()); // the description longer than the chunk
    let big = lout_data(1, 7, 1, &vec![b'x'; LYT_CHUNK_MAX], b"", b"");
    let v2 = lout_data(2, 7, 1, b"doc", b"", b"");
    for bad in [cut, raw_chunk(b"lout", &inner), raw_chunk(b"lout", &big), raw_chunk(b"lout", &v2), raw_chunk(b"lout", &good[..10])] {
        let t = [layr.clone(), bad].concat();
        let was = t.clone();
        assert_eq!(lyt_chunk_get(&t), None);
        assert_eq!(t, was);
    }
    // A chunk that would pass LYT_CHUNK_MAX (reserved bytes it must keep) is refused, the tail unchanged.
    let mut full = raw_chunk(b"lout", &lout_data(1, 1, 1, b"", b"", &vec![0u8; LYT_CHUNK_MAX - 30]));
    let was = full.clone();
    assert!(!lyt_chunk_set(&mut full, &ch));
    assert_eq!(full, was);
    // Bytes after the chunks that are no chunk: nothing to append after.
    let mut junk = [note.clone(), vec![1, 2, 3]].concat();
    assert!(!lyt_chunk_set(&mut junk, &ch));
    assert_eq!(junk, [note.clone(), vec![1, 2, 3]].concat());

    // Written and read back with the page: the chunk and the others, in order.
    let mut p = page_new(W, H, paper_layout(LYT_ROLE_REPEAT, 7));
    page_add(&mut p, line(TOOL_PENCIL, 100.0, 200.0, 600.0, 220.0, 0.6, 3));
    p.tail = [note.clone()].concat();
    assert!(lyt_chunk_set(&mut p.tail, &ch));
    let mut bytes = Vec::new();
    assert_eq!(page_serialize(&p, &mut bytes), 0);
    let mut back = None;
    assert_eq!(page_deserialize(&bytes, &mut back), 0);
    let back = back.unwrap();
    assert!(!back.readonly);
    assert_eq!(back.paper, p.paper);
    assert_eq!(back.tail, p.tail);
    assert_eq!(lyt_chunk_get(&back.tail), Some(ch));
}

// lyt_tail_known: one readable `lout` chunk is known; an empty tail, `lout` with `layr`, a version 2 `lout`, and
// trailing bytes that are no chunk are not.
#[test]
fn which_tails_are_known() {
    let ch = chunk_of(3, &doc_a(), "");
    let mut one = Vec::new();
    assert!(lyt_chunk_set(&mut one, &ch));
    assert!(lyt_tail_known(&one));
    assert!(!lyt_tail_known(&[]));
    let with_layr = [one.clone(), raw_chunk(b"layr", &[1, 0, 0])].concat();
    assert!(!lyt_tail_known(&with_layr));
    assert!(!lyt_tail_known(&raw_chunk(b"lout", &lout_data(2, 3, 1, b"d", b"", b""))));
    assert!(!lyt_tail_known(&[one.clone(), vec![0, 1, 2]].concat()));
    assert!(!lyt_tail_known(&[one.clone(), b"lout\x05\0\0\0ab".to_vec()].concat()), "a chunk cut short");
    // Two `lout` chunks, the first readable: the second is carried.
    assert!(lyt_tail_known(&[one.clone(), one.clone()].concat()));
}

// Compaction (bgwork_compact.rs, as test_inkwire.rs's known_tips_are_compacted): a layout page whose `lout` chunk this
// version reads is compacted (an erase stroke that changes nothing goes, the file gets smaller) and its tail stays
// byte for byte; a page with `lout` and an unknown chunk is left exactly as it was.
#[test]
fn compaction_keeps_the_chunk() {
    let root = fresh_root("compact");
    let mut nb = notebook("Compact");
    assert_eq!(store_add_page(&mut nb, 1, PAPER_MEDIUM), 0);
    let doc = doc_a();
    let id = lyt_claim(nb.id.as_str(), &doc).unwrap();
    let mut tails = Vec::new();
    for (i, extra) in [None, Some(raw_chunk(b"note", b"xyz"))].into_iter().enumerate() {
        let mut p = page_new(W, H, PAPER_MEDIUM);
        p.nb.set_bytes(nb.id.as_bytes());
        page_add(&mut p, line(TOOL_BALLPOINT, 300.0, 500.0, 900.0, 520.0, 0.7, 11));
        page_add(&mut p, rubber(270.0, 505.0, 930.0, 515.0, 12)); // takes the line away entirely
        page_add(&mut p, line(TOOL_FINELINER, 300.0, 1600.0, 1500.0, 1650.0, 0.6, 17));
        page_add(&mut p, rubber(1500.0, 2100.0, 1700.0, 2200.0, 18)); // over blank paper
        assert!(lyt_page_set(&mut p, id, LYT_ROLE_REPEAT, &doc, Some(&vars(&[("date", "2027-01-04")]))));
        if let Some(x) = extra {
            p.tail.extend_from_slice(&x);
        }
        assert_eq!(store_save_page(&nb, i as i32, &p), 0);
        tails.push(p.tail.clone());
    }
    let was: Vec<Vec<u8>> = (0..2).map(|i| std::fs::read(page_file(&nb, nb.page_ids[i])).unwrap()).collect();
    for i in 0..2 {
        assert_eq!(compact_note_page(nb.id.as_str(), nb.page_ids[i]), 0);
    }
    assert_eq!(bg_compact_pages(nb.id.as_str(), DPI), 0);
    let now: Vec<Vec<u8>> = (0..2).map(|i| std::fs::read(page_file(&nb, nb.page_ids[i])).unwrap()).collect();
    assert!(now[0].len() < was[0].len(), "the layout page is compacted: {} -> {}", was[0].len(), now[0].len());
    assert_eq!(now[1], was[1], "lout and an unknown chunk: left as it is");
    let mut back = None;
    assert_eq!(store_read_page(&nb, 0, &mut back), 0);
    let back = back.unwrap();
    assert_eq!(back.tail, tails[0], "the chunk byte for byte");
    assert!((1..4).contains(&back.strokes.len()), "{} strokes left", back.strokes.len());
    assert_eq!(back.paper, paper_layout(LYT_ROLE_REPEAT, id));
    let (d, v) = lyt_of_page(&back).unwrap();
    assert_eq!(*d, doc);
    assert_eq!(v.get("date"), Some("2027-01-04"));
    // the drawing through lane B's renderer (integration, #493): the compacted page draws its layout, dated, exactly
    // as the page did before compaction
    let mut before = page_new(W, H, PAPER_MEDIUM);
    before.nb.set_bytes(nb.id.as_bytes());
    assert!(lyt_page_set(&mut before, id, LYT_ROLE_REPEAT, &doc, Some(&vars(&[("date", "2027-01-04")]))));
    let drawn = paper_px(&before);
    assert!(inked(&drawn) > 1000, "the layout draws");
    assert!(paper_px(&back) == drawn, "the compacted page draws its layout as before");
    std::fs::remove_dir_all(root).unwrap();
}

// A centered page with a background (#527), claimed in a notebook, copied to another (lyt_copy_across) and compacted
// there keeps its chunk byte for byte and draws as it did.
#[test]
fn a_centered_page_travels() {
    let root = fresh_root("centered");
    let mut src = notebook("Centered");
    let d = lyt_preset("folio").unwrap();
    put_on(&src, 0, &d, "date=2027-04-12\n");
    let from = load(&src, 0);
    let drawn = paper_px(&from);
    assert!(inked(&drawn) > 1000);
    let mut dst = notebook("Elsewhere");
    let mut out = Vec::new();
    assert_eq!(store_copy_pages_to(&src, &[src.page_ids[0]], &mut dst, 1, &mut out), 0);
    let p = load(&dst, 1);
    assert_eq!(p.tail, from.tail, "the chunk byte for byte (the same id free in dst)");
    let pid = dst.page_ids[1];
    assert_eq!(compact_note_page(dst.id.as_str(), pid), 0);
    assert_eq!(bg_compact_pages(dst.id.as_str(), DPI), 0);
    let mut back = None;
    assert_eq!(store_read_page(&dst, 1, &mut back), 0);
    let back = back.unwrap();
    assert_eq!(back.tail, from.tail);
    let (doc, v) = lyt_of_page(&back).unwrap();
    assert!(lyt_frame_of(&doc).is_some() && lyt_back(&doc).is_some() && v.get("date") == Some("2027-04-12"));
    assert!(paper_px(&back) == drawn, "draws as it did");
    let _ = &mut src;
    std::fs::remove_dir_all(root).unwrap();
}

// ---- claims ----

/// Two layouts whose keys share their low 24 bits (as ids: 0 is 1), found by a bounded search over a heading's text.
fn colliding() -> (LytDoc, LytDoc) {
    let mut seen: HashMap<u32, usize> = HashMap::new();
    for i in 0..400_000usize {
        let id = ((lyt_key(&heading_doc(&format!("T{i}"))) & 0xFF_FFFF) as u32).max(1);
        if let Some(&j) = seen.get(&id) {
            return (heading_doc(&format!("T{j}")), heading_doc(&format!("T{i}")));
        }
        seen.insert(id, i);
    }
    panic!("no two keys share their low 24 bits");
}
fn low24(d: &LytDoc) -> u32 {
    ((lyt_key(d) & 0xFF_FFFF) as u32).max(1)
}
fn index_lines(dir: &str) -> Vec<String> {
    String::from_utf8(std::fs::read(format!("{dir}/index.ini")).unwrap_or_default()).unwrap().lines().map(str::to_string).collect()
}

// Content-keyed claims: the same layout twice is one id and one file, written once (never rewritten); two layouts
// whose keys share their low 24 bits get ids one apart; a file changed by hand is never overwritten (the layout
// moves on); index.ini lists `<id>=<key>` lines; lyt_load reads a file back; lyt_claim_in works on a folder by path.
#[test]
fn claims_are_content_keyed() {
    let root = fresh_root("claims");
    let nb = notebook("Claims");
    let dir = layouts_of(&nb);
    let a = doc_a();
    let id = lyt_claim(nb.id.as_str(), &a).unwrap();
    assert_eq!(id, low24(&a));
    let path = format!("{dir}/{id:06x}.layout");
    assert_eq!(std::fs::read(&path).unwrap(), lyt_write(&a).into_bytes());
    let meta = |p: &str| {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(p).unwrap();
        (m.ino(), m.mtime(), m.mtime_nsec())
    };
    let first = meta(&path);
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(lyt_claim(nb.id.as_str(), &a), Some(id));
    assert_eq!(meta(&path), first, "a claimed file is never rewritten");
    assert_eq!(layout_files(&dir), vec![format!("{id:06x}.layout")]);
    assert_eq!(index_lines(&dir), vec![format!("{id:06x}={:016x}", lyt_key(&a))]);
    assert_eq!(lyt_load(nb.id.as_str(), id), Some(a.clone()));
    assert_eq!(lyt_load(nb.id.as_str(), 0), None);
    assert_eq!(lyt_load(nb.id.as_str(), id + 1), None);

    // Two layouts, one low 24 bits: the second steps on by one, and each finds its own again.
    let (x, y) = colliding();
    let ix = lyt_claim(nb.id.as_str(), &x).unwrap();
    let iy = lyt_claim(nb.id.as_str(), &y).unwrap();
    assert_eq!(ix, low24(&x));
    assert_eq!(iy, if ix == 0xFF_FFFF { 1 } else { ix + 1 }, "stepped past the other's file");
    assert_eq!(lyt_claim(nb.id.as_str(), &x), Some(ix));
    assert_eq!(lyt_claim(nb.id.as_str(), &y), Some(iy));
    assert_eq!(lyt_load(nb.id.as_str(), iy), Some(y.clone()));

    // A file changed by hand is never overwritten: the layout takes the next id, the changed file stays.
    std::fs::write(&path, b"grimoire-layout 1\nroot=1\nn.1=blank\n").unwrap();
    let again = lyt_claim(nb.id.as_str(), &a).unwrap();
    assert_ne!(again, id);
    assert_eq!(std::fs::read(&path).unwrap(), b"grimoire-layout 1\nroot=1\nn.1=blank\n");
    assert_eq!(lyt_load(nb.id.as_str(), again), Some(a.clone()));
    assert!(!index_lines(&dir).contains(&format!("{id:06x}={:016x}", lyt_key(&a))), "the line that was wrong is dropped");

    // A notebook folder by path (a planner's work folder).
    let work = root.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let w = lyt_claim_in(work.to_str().unwrap(), &a).unwrap();
    assert_eq!(w, low24(&a));
    assert_eq!(std::fs::read(work.join(format!("layouts/{w:06x}.layout"))).unwrap(), lyt_write(&a).into_bytes());
    // A description lyt_check refuses is never claimed.
    let mut broken = a.clone();
    broken.root = 99;
    assert_eq!(lyt_claim(nb.id.as_str(), &broken), None);
    assert_eq!(lyt_claim("../x", &a), None);
    std::fs::remove_dir_all(root).unwrap();
}

// index.ini is a cache and the files the truth: after claimed files are deleted by hand, claiming a layout writes it
// again under the id index.ini gives it (not the first free one: pages may name that id); another layout can take an
// id whose file is gone (the old line dropped), and a page on that id then draws what the file holds now, not what
// was cached. The notebook takes at most LYT_PER_NOTEBOOK_MAX layout files.
#[test]
fn missing_files_and_the_cap() {
    let root = fresh_root("missing");
    let nb = notebook("Missing");
    let dir = layouts_of(&nb);
    let (x, y) = colliding();
    let ix = lyt_claim(nb.id.as_str(), &x).unwrap();
    let iy = lyt_claim(nb.id.as_str(), &y).unwrap();
    let file = |d: &str, id: u32| format!("{d}/{id:06x}.layout");
    std::fs::remove_file(file(&dir, ix)).unwrap();
    std::fs::remove_file(file(&dir, iy)).unwrap();
    assert_eq!(lyt_claim(nb.id.as_str(), &y), Some(iy), "written again where index.ini says, though ix is free");
    assert_eq!(std::fs::read(file(&dir, iy)).unwrap(), lyt_write(&y).into_bytes());
    assert!(!std::path::Path::new(&file(&dir, ix)).exists());
    let mut p = page_new(W, H, paper_layout(LYT_ROLE_REPEAT, ix));
    p.nb.set_bytes(nb.id.as_bytes());
    assert!(lyt_of_page(&p).is_none(), "no chunk and no file");
    assert_eq!(lyt_claim(nb.id.as_str(), &x), Some(ix));
    assert_eq!(*lyt_of_page(&p).unwrap().0, x);

    // Another notebook: x's file deleted by hand, y (the same low 24 bits) takes the id.
    let nb2 = notebook("Second");
    let dir2 = layouts_of(&nb2);
    let i2 = lyt_claim(nb2.id.as_str(), &x).unwrap();
    assert_eq!(i2, ix);
    let mut q = page_new(W, H, paper_layout(LYT_ROLE_REPEAT, i2));
    q.nb.set_bytes(nb2.id.as_bytes());
    assert_eq!(*lyt_of_page(&q).unwrap().0, x);
    std::fs::remove_file(file(&dir2, i2)).unwrap();
    assert_eq!(lyt_claim(nb2.id.as_str(), &y), Some(i2), "y takes the id whose file is gone");
    assert_eq!(*lyt_of_page(&q).unwrap().0, y, "the page draws what the file holds now, not the cached layout");
    assert_eq!(index_lines(&dir2), vec![format!("{i2:06x}={:016x}", lyt_key(&y))], "x's line went with its file");
    assert_eq!(lyt_claim(nb2.id.as_str(), &x), Some(if i2 == 0xFF_FFFF { 1 } else { i2 + 1 }));

    // The cap: LYT_PER_NOTEBOOK_MAX layout files and no more.
    let nb3 = notebook("Full");
    let dir3 = layouts_of(&nb3);
    std::fs::create_dir_all(&dir3).unwrap();
    for i in 1..=LYT_PER_NOTEBOOK_MAX as u32 {
        std::fs::write(format!("{dir3}/{:06x}.layout", 0x400000 + i), b"grimoire-layout 1\nroot=1\nn.1=blank\n").unwrap();
    }
    assert_eq!(lyt_claim(nb3.id.as_str(), &doc_b()), None, "full");
    std::fs::remove_file(format!("{dir3}/{:06x}.layout", 0x400001)).unwrap();
    let ib = lyt_claim(nb3.id.as_str(), &doc_b()).unwrap();
    assert_eq!(lyt_load(nb3.id.as_str(), ib), Some(doc_b()));
    assert!(index_lines(&dir3).len() <= LYT_PER_NOTEBOOK_MAX);
    assert_eq!(lyt_claim(nb3.id.as_str(), &doc_a()), None, "full again");
    assert_eq!(lyt_claim(nb3.id.as_str(), &doc_b()), Some(ib), "a layout it has is still found");
    std::fs::remove_dir_all(root).unwrap();
}

// ---- how a page finds its layout ----

// The order of 3.2: a chunk naming the value's id draws its own description (whatever the file holds); a chunk of
// another id (left by an undo) gives way to the notebook's file, its bindings still the page's; no file, nothing. A
// page with no chunk (added after a layout page) draws from the file, as does notebook.ini's paper. Two chunks that
// claim one key with different descriptions each draw their own (the cache is keyed by the description's bytes).
#[test]
fn how_a_page_finds_its_layout() {
    let root = fresh_root("resolve");
    let mut nb = notebook("Resolve");
    let (a, b) = (doc_a(), doc_b());
    let ia = lyt_claim(nb.id.as_str(), &a).unwrap();
    let ib = low24(&b);
    assert_ne!(ia, ib);
    let mut p = page_new(W, H, paper_layout(LYT_ROLE_FIXED, ia));
    p.nb.set_bytes(nb.id.as_bytes());
    assert!(lyt_of_page(&p).is_some_and(|(d, v)| *d == a && v.pairs.is_empty()), "no chunk: the file");
    assert!(lyt_chunk_set(&mut p.tail, &chunk_of(ia, &b, "date=2027-03-01\n")));
    let (d, v) = lyt_of_page(&p).unwrap();
    assert_eq!((&*d, v.date()), (&b, Some(CivilDate { y: 2027, m: 3, d: 1 })), "the chunk names the id: its own layout");
    assert!(lyt_chunk_set(&mut p.tail, &chunk_of(ib, &b, "date=2027-03-02\n")));
    let (d, v) = lyt_of_page(&p).unwrap();
    assert_eq!((&*d, v.get("date")), (&a, Some("2027-03-02")), "another id: the file, with the chunk's bindings");
    p.paper = paper_layout(LYT_ROLE_REPEAT, 0x00abcd);
    assert!(lyt_of_page(&p).is_none(), "no chunk of its id and no file");
    p.paper = PAPER_MEDIUM;
    assert!(lyt_of_page(&p).is_none());
    p.paper = PaperKind(0x6300_0000 | ia); // (role 3: a newer version's)
    assert!(lyt_of_page(&p).is_none());

    // A notebook started on a; a page added after it draws a, dated the day it was added (#527: its chunk holds a
    // and date=today), as the first page is.
    assert_eq!(lyt_start_notebook(&mut nb, &a, Some(calendar_today())), 0);
    let today = civil_text(calendar_today());
    assert_eq!(lyt_of_page(&load(&nb, 0)).unwrap().1.get("date"), Some(today.as_str()));
    let paper = nb.paper;
    assert_eq!(store_add_page(&mut nb, 1, paper), 0);
    let added = load(&nb, 1);
    assert_eq!(lyt_chunk_get(&added.tail).map(|c| (c.id, c.key)), Some((ia, lyt_key(&a))));
    assert_eq!(added.paper, paper_layout(LYT_ROLE_REPEAT, ia));
    let (d, v) = lyt_of_page(&added).unwrap();
    assert_eq!((&*d, v.get("date")), (&a, Some(today.as_str())));
    // (a batch of pages: each dated, the same bytes; a page on no layout: no chunk)
    let mut undo = None;
    assert_eq!(store_add_pages(&mut nb, 2, 2, paper, &mut undo), 0);
    for i in [2, 3] {
        assert_eq!(lyt_of_page(&load(&nb, i)).unwrap().1.get("date"), Some(today.as_str()));
    }
    assert_eq!(store_add_page(&mut nb, 4, PAPER_DOTS), 0);
    assert!(lyt_chunk_get(&load(&nb, 4).tail).is_none());
    assert_eq!(lyt_of_paper(nb.id.as_str(), nb.paper).as_deref(), Some(&a));
    assert!(lyt_of_paper(nb.id.as_str(), PAPER_DOTS).is_none());

    // One key field, two descriptions: each page its own.
    let key = 0x1234_5678_9abc_def0u64;
    let mut p1 = page_new(W, H, paper_layout(LYT_ROLE_REPEAT, 5));
    let mut p2 = page_new(W, H, paper_layout(LYT_ROLE_REPEAT, 5));
    assert!(lyt_chunk_set(&mut p1.tail, &LytChunk { id: 5, key, doc: lyt_write(&a).into_bytes(), vars: Vec::new() }));
    assert!(lyt_chunk_set(&mut p2.tail, &LytChunk { id: 5, key, doc: lyt_write(&b).into_bytes(), vars: Vec::new() }));
    for _ in 0..2 {
        assert_eq!(*lyt_of_page(&p1).unwrap().0, a);
        assert_eq!(*lyt_of_page(&p2).unwrap().0, b);
    }
    std::fs::remove_dir_all(root).unwrap();
}

// lyt_page_set puts the value and the chunk on a page: bindings given are written, else the chunk's kept, else none;
// a bad id, role or description, or a chunk past the cap, leaves the page as it was.
#[test]
fn putting_a_layout_on_a_page() {
    let a = doc_a();
    let mut p = page_new(W, H, PAPER_MEDIUM);
    let note = raw_chunk(b"note", b"n");
    p.tail = note.clone();
    assert!(lyt_page_set(&mut p, 9, LYT_ROLE_FIXED, &a, Some(&vars(&[("unit", "day"), ("date", "2027-01-04")]))));
    assert_eq!(p.paper, paper_layout(LYT_ROLE_FIXED, 9));
    assert!(p.tail.starts_with(&note));
    let c = lyt_chunk_get(&p.tail).unwrap();
    assert_eq!((c.id, c.key, c.doc.clone(), c.vars.clone()), (9, lyt_key(&a), lyt_write(&a).into_bytes(), b"date=2027-01-04\nunit=day\n".to_vec()));
    assert!(lyt_page_set(&mut p, 10, LYT_ROLE_REPEAT, &doc_b(), None));
    assert_eq!(lyt_chunk_get(&p.tail).unwrap().vars, b"date=2027-01-04\nunit=day\n".to_vec(), "bindings kept");
    assert!(lyt_page_set(&mut p, 10, LYT_ROLE_REPEAT, &doc_b(), Some(&LytVars::default())));
    assert!(lyt_chunk_get(&p.tail).unwrap().vars.is_empty());
    let was = (p.paper, p.tail.clone());
    let mut broken = a.clone();
    broken.nodes.clear();
    for (id, role, d) in [(0u32, 0, &a), (0x100_0000, 0, &a), (3, 2, &a), (3, 0, &broken)] {
        assert!(!lyt_page_set(&mut p, id, role, d, None));
        assert_eq!((p.paper, p.tail.clone()), was);
    }
    let mut q = page_new(W, H, PAPER_MEDIUM);
    q.tail = raw_chunk(b"lout", &lout_data(1, 1, 1, b"", b"", &vec![0u8; LYT_CHUNK_MAX - 100]));
    let was = q.tail.clone();
    assert!(!lyt_page_set(&mut q, 4, 0, &a, None), "past LYT_CHUNK_MAX");
    assert_eq!((q.paper, q.tail.clone()), (PAPER_MEDIUM, was));
}

// lyt_start_notebook on a notebook store_create_oriented just made (sideways too): its first page and notebook.ini
// are on the layout, the page carries it in its chunk, and it all resolves after the notebook is opened again.
#[test]
fn a_notebook_started_on_a_layout() {
    let root = fresh_root("start");
    for landscape in [false, true] {
        let mut nb = NotebookInfo::default();
        assert_eq!(store_create_oriented("Planned", "", PAPER_MEDIUM, landscape, &mut nb), 0);
        let a = lyt_preset("week-notes").unwrap();
        assert_eq!(lyt_start_notebook(&mut nb, &a, Some(calendar_today())), 0);
        let id = lyt_claim(nb.id.as_str(), &a).unwrap();
        assert_eq!(nb.paper, paper_layout(LYT_ROLE_REPEAT, id));
        let mut back = NotebookInfo::default();
        assert_eq!(store_load_info(nb.id.as_str(), &mut back), 0);
        assert_eq!(back.paper, nb.paper);
        assert_eq!((back.page_w > back.page_h), landscape);
        let mut p = None;
        assert_eq!(store_load_page(&back, 0, back.page_w, back.page_h, &mut p), 0);
        let p = p.unwrap();
        assert_eq!(p.paper, nb.paper);
        assert_eq!(lyt_chunk_get(&p.tail).map(|c| (c.id, c.key)), Some((id, lyt_key(&a))));
        assert_eq!(*lyt_of_page(&p).unwrap().0, a);
        assert_eq!(lyt_of_paper(back.id.as_str(), back.paper).as_deref(), Some(&a));
        assert_eq!(lyt_pages_using(&back, id), vec![back.page_ids[0]]);
    }
    let mut nb = NotebookInfo::default();
    nb.id.set("no-such-notebook");
    assert_eq!(lyt_start_notebook(&mut nb, &doc_a(), Some(calendar_today())), -1);
    assert_eq!(lyt_claim("no-such-notebook", &doc_a()), None);
    assert!(!root.join("notebooks/no-such-notebook").exists(), "no folder made for it");
    std::fs::remove_dir_all(root).unwrap();
}

// ---- Copy to notebook ----

/// A page of nb at index on layout doc (its chunk with bindings `v`), with a stroke so its bytes are its own.
fn put_on(nb: &NotebookInfo, index: i32, doc: &LytDoc, v: &str) -> u32 {
    let id = lyt_claim(nb.id.as_str(), doc).unwrap();
    let mut p = load(nb, index);
    page_add(&mut p, line(TOOL_PENCIL, 100.0, 300.0 + 40.0 * index as f32, 700.0, 320.0, 0.6, 0x40 + index as u32));
    assert!(lyt_page_set(&mut p, id, LYT_ROLE_REPEAT, doc, Some(&lyt_vars_parse(v.as_bytes()).unwrap())));
    assert_eq!(store_save_page(nb, index, &p), 0);
    id
}
fn value_bytes(path: &str) -> u32 {
    let d = std::fs::read(path).unwrap();
    u32::from_le_bytes([d[16], d[17], d[18], d[19]])
}
/// The page file made read-only: a critical chunk (an uppercase tag) after its chunks.
fn make_read_only(nb: &NotebookInfo, pid: u32) {
    let path = page_file(nb, pid);
    let mut d = std::fs::read(&path).unwrap();
    d.extend_from_slice(&raw_chunk(b"Abcd", b""));
    std::fs::write(&path, &d).unwrap();
    let ix = nb.page_ids.iter().position(|&p| p == pid).unwrap() as i32;
    assert!(load(nb, ix).readonly);
}
/// dst's layouts/<id>.layout taken by another layout, by hand (so the source's layout needs another id there).
fn occupy(dst: &NotebookInfo, id: u32) {
    let dir = layouts_of(dst);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/{id:06x}.layout"), lyt_write(&heading_doc("dst's own"))).unwrap();
}

// (1) The source layout's id is another layout's in dst: the copy's value (bytes 16..20) and its chunk name dst's id
// for the source layout, it draws the source layout, and its bindings are kept. (6) A page already pointing at
// dst's id for the same layout is copied byte for byte.
#[test]
fn copy_points_pages_at_their_layout_in_the_destination() {
    let root = fresh_root("copy-1");
    let mut src = notebook("Source");
    assert_eq!(store_add_page(&mut src, 1, PAPER_MEDIUM), 0);
    let a = doc_a();
    let ia = put_on(&src, 0, &a, "date=2027-01-04\n");
    let mut dst = notebook("Dest");
    occupy(&dst, ia);
    let mut out = Vec::new();
    assert_eq!(store_copy_pages_to(&src, &[src.page_ids[0]], &mut dst, 1, &mut out), 0);
    let to = out[0].to;
    let want = if ia == 0xFF_FFFF { 1 } else { ia + 1 };
    assert_eq!(value_bytes(&page_file(&dst, to)), paper_layout(LYT_ROLE_REPEAT, want).0);
    assert_eq!(std::fs::read(format!("{}/{want:06x}.layout", layouts_of(&dst))).unwrap(), lyt_write(&a).into_bytes());
    let p = load(&dst, 1);
    let c = lyt_chunk_get(&p.tail).unwrap();
    assert_eq!((c.id, c.key), (want, lyt_key(&a)));
    let (d, v) = lyt_of_page(&p).unwrap();
    assert_eq!((&*d, v.get("date")), (&a, Some("2027-01-04")));
    assert_eq!(p.strokes.len(), 1);
    // drawn through lane B's renderer (integration, #493): the copy draws what the source page draws, dated, though
    // dst holds another layout under the source's id
    let from = load(&src, 0);
    let drawn = paper_px(&from);
    assert!(inked(&drawn) > 1000 && paper_px(&p) == drawn, "the copy draws the source's layout");
    // (dst's own layout under ia is untouched)
    assert_eq!(lyt_load(dst.id.as_str(), ia), Some(heading_doc("dst's own")));
    // Duplicate page (Copy page within the notebook): the copy is the page file, its chunk with it, and draws the same
    let n = src.npages();
    assert_eq!(store_duplicate_page(&mut src, 0, n), 0);
    let dup = load(&src, n);
    assert_eq!(dup.tail, from.tail, "the chunk travels with the page");
    assert_eq!(dup.paper, from.paper);
    assert!(paper_px(&dup) == drawn, "the duplicate draws the same");

    // (6) The same id in both: byte for byte.
    let mut dst2 = notebook("Same");
    assert_eq!(lyt_claim(dst2.id.as_str(), &a), Some(ia));
    let bytes = std::fs::read(page_file(&src, src.page_ids[0])).unwrap();
    assert_eq!(store_copy_pages_to(&src, &[src.page_ids[0]], &mut dst2, 0, &mut out), 0);
    assert_eq!(std::fs::read(page_file(&dst2, out[0].to)).unwrap(), bytes);
    // A page on no layout is not touched either.
    let plain = std::fs::read(page_file(&src, src.page_ids[1])).unwrap();
    assert_eq!(store_copy_pages_to(&src, &[src.page_ids[1]], &mut dst2, 0, &mut out), 0);
    assert_eq!(std::fs::read(page_file(&dst2, out[0].to)).unwrap(), plain);
    std::fs::remove_dir_all(root).unwrap();
}

// (2) Layout A applied, then B, then undone (the value back on A's id, B's chunk left): the copy draws A, from src's
// file, with the bindings the page drew with. (3) A page with no chunk gets one. (7) A layout page with neither a
// chunk of its id nor a source file becomes Blank, with no chunk, in dst.
#[test]
fn copy_resolves_as_the_page_draws() {
    let root = fresh_root("copy-2");
    let mut src = notebook("Source");
    for i in 1..3 {
        assert_eq!(store_add_page(&mut src, i, PAPER_MEDIUM), 0);
    }
    let (a, b) = (doc_a(), doc_b());
    let ia = put_on(&src, 0, &a, "date=2027-02-01\n");
    let ib = put_on(&src, 0, &b, "date=2027-02-02\n");
    let mut p = load(&src, 0);
    p.paper = paper_layout(LYT_ROLE_REPEAT, ia); // (history.rs undoes a paper change so: the value alone)
    assert_eq!(store_save_page(&src, 0, &p), 0);
    assert_eq!(lyt_chunk_get(&load(&src, 0).tail).map(|c| c.id), Some(ib));
    assert_eq!(*lyt_of_page(&load(&src, 0)).unwrap().0, a);
    // (3) a chunk-less page on A; (7) a page on an id with no file and no chunk.
    let mut q = load(&src, 1);
    q.paper = paper_layout(LYT_ROLE_FIXED, ia);
    assert_eq!(store_save_page(&src, 1, &q), 0);
    let mut r = load(&src, 2);
    r.paper = paper_layout(LYT_ROLE_REPEAT, 0x00fade);
    r.tail = raw_chunk(b"note", b"kept");
    assert_eq!(store_save_page(&src, 2, &r), 0);

    let mut dst = notebook("Dest");
    occupy(&dst, ia);
    let mut out = Vec::new();
    assert_eq!(store_copy_pages_to(&src, &src.page_ids.clone(), &mut dst, 1, &mut out), 0);
    let want = if ia == 0xFF_FFFF { 1 } else { ia + 1 };
    let p = load(&dst, 1);
    let (d, v) = lyt_of_page(&p).unwrap();
    assert_eq!((&*d, v.get("date")), (&a, Some("2027-02-02")), "the undone page draws A with its chunk's bindings");
    assert_eq!(lyt_chunk_get(&p.tail).map(|c| (c.id, c.doc)), Some((want, lyt_write(&a).into_bytes())));
    assert_eq!(p.paper, paper_layout(LYT_ROLE_REPEAT, want));
    let q = load(&dst, 2);
    assert_eq!(q.paper, paper_layout(LYT_ROLE_FIXED, want), "the role is kept");
    assert_eq!(lyt_chunk_get(&q.tail).map(|c| (c.id, c.key, c.vars.is_empty())), Some((want, lyt_key(&a), true)), "a chunk now");
    let r = load(&dst, 3);
    assert_eq!(r.paper, PAPER_BLANK, "nothing to draw: Blank, never one of dst's layouts");
    assert!(lyt_chunk_get(&r.tail).is_none());
    assert_eq!(r.tail, raw_chunk(b"note", b"kept"), "other chunks travel");
    assert_eq!(layout_files(&layouts_of(&dst)), vec![format!("{ia:06x}.layout"), format!("{want:06x}.layout")]);
    std::fs::remove_dir_all(root).unwrap();
}

// (4) A read-only layout page that needs a change is refused: the copy fails with no page or layout file left in dst.
// (5) A failure after the first page (a read-only second page) takes back the layout file the first page's copy
// wrote; a later copy claims the same id again (index.ini's line for the missing file).
#[test]
fn a_failed_copy_leaves_no_layout_behind() {
    let root = fresh_root("copy-3");
    let mut src = notebook("Source");
    assert_eq!(store_add_page(&mut src, 1, PAPER_MEDIUM), 0);
    let a = doc_a();
    let ia = put_on(&src, 0, &a, "");
    put_on(&src, 1, &a, "");
    make_read_only(&src, src.page_ids[1]);
    let mut dst = notebook("Dest");
    occupy(&dst, ia);
    let ddir = dir_of(&dst);
    let ldir = layouts_of(&dst);
    let before = (listing(&ddir), layout_files(&ldir), dst.page_ids.clone());
    let mut out = Vec::new();
    // (4) the read-only page alone
    assert_eq!(store_copy_pages_to(&src, &[src.page_ids[1]], &mut dst, 0, &mut out), -1);
    assert_eq!((listing(&ddir), layout_files(&ldir), dst.page_ids.clone()), before);
    // (5) a good page, then the read-only one
    assert_eq!(store_copy_pages_to(&src, &src.page_ids.clone(), &mut dst, 0, &mut out), -1);
    assert!(out.is_empty());
    assert_eq!((listing(&ddir), layout_files(&ldir), dst.page_ids.clone()), before, "no page, no layout file left");
    // The good page alone now: the id index.ini named for the file taken back.
    assert_eq!(store_copy_pages_to(&src, &[src.page_ids[0]], &mut dst, 0, &mut out), 0);
    let want = if ia == 0xFF_FFFF { 1 } else { ia + 1 };
    assert_eq!(load(&dst, 0).paper, paper_layout(LYT_ROLE_REPEAT, want));
    assert_eq!(lyt_load(dst.id.as_str(), want), Some(a.clone()));
    // A read-only page that needs no change is copied byte for byte.
    let mut same = notebook("Same");
    assert_eq!(lyt_claim(same.id.as_str(), &a), Some(ia));
    let ro = std::fs::read(page_file(&src, src.page_ids[1])).unwrap();
    assert_eq!(store_copy_pages_to(&src, &[src.page_ids[1]], &mut same, 0, &mut out), 0);
    assert_eq!(std::fs::read(page_file(&same, out[0].to)).unwrap(), ro);
    std::fs::remove_dir_all(root).unwrap();
}

// lyt_raw_files: the layout files, index.ini and planner.ini of a notebook's layouts/ (plain files only), sorted by
// name; anything else there is left out.
#[test]
fn raw_files_of_a_notebook() {
    let root = fresh_root("raw");
    let nb = notebook("Raw");
    let dir = dir_of(&nb);
    assert!(lyt_raw_files(&dir).is_empty());
    let ia = lyt_claim(nb.id.as_str(), &doc_a()).unwrap();
    let ib = lyt_claim(nb.id.as_str(), &doc_b()).unwrap();
    let ldir = layouts_of(&nb);
    std::fs::write(format!("{ldir}/planner.ini"), b"grimoire-planner 1\n").unwrap();
    std::fs::write(format!("{ldir}/notes.txt"), b"no").unwrap();
    std::fs::write(format!("{ldir}/ABCDEF.layout"), b"upper").unwrap();
    std::os::unix::fs::symlink(format!("{ldir}/planner.ini"), format!("{ldir}/00beef.layout")).unwrap();
    std::fs::create_dir_all(format!("{ldir}/00cafe.layout")).unwrap();
    let got = lyt_raw_files(&dir);
    let mut want = vec![format!("{ia:06x}.layout"), format!("{ib:06x}.layout"), "index.ini".to_string(), "planner.ini".to_string()];
    want.sort();
    assert_eq!(got.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(), want);
    for (n, b) in &got {
        assert_eq!(b, &std::fs::read(format!("{ldir}/{n}")).unwrap());
    }
    std::fs::remove_dir_all(root).unwrap();
}

// ---- My layouts ----

// The library in root/layouts/: save, list (dot files and other files hidden, a file that does not read listed with
// why, sorted with case ignored), read, rename (a case-only rename too), replace, delete; the Name, Exists and Full
// refusals; the last layout and the draft.
#[test]
fn my_layouts() {
    let root = fresh_root("library");
    assert_eq!(lyt_library_dir(), format!("{}/layouts", root.to_str().unwrap()));
    assert!(lyt_library_list().is_empty());
    let a = doc_a();
    assert_eq!(lyt_library_save(&a, "  Week plan ", None), Ok("Week plan.layout".to_string()));
    let back = lyt_library_read("Week plan.layout").unwrap();
    assert_eq!(back.name(), "Week plan");
    let mut named = a.clone();
    named.set_head("name", "Week plan");
    assert_eq!(back, named);
    let l = lyt_library_list();
    assert_eq!(l, vec![LytEntry { name: "Week plan".into(), file: "Week plan.layout".into(), key: lyt_key(&named), bad: None }]);

    for bad in ["", "   ", "a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b", "tab\there", ".hidden", "trail.", &"x".repeat(96)] {
        assert_eq!(lyt_library_save(&a, bad, None), Err(LytSaveErr::Name), "{bad:?}");
    }
    assert_eq!(lyt_library_save(&a, &"x".repeat(95), None).map(|f| f.len()), Ok(95 + 7));
    assert!(lyt_library_delete(&format!("{}.layout", "x".repeat(95))));
    assert_eq!(lyt_library_save(&a, "Week plan", None), Err(LytSaveErr::Exists));
    assert_eq!(lyt_library_save(&a, "WEEK PLAN", None), Err(LytSaveErr::Exists), "a card ignores case");
    // Replace: the same file overwritten; then a new name, the old file gone.
    let b = doc_b();
    assert_eq!(lyt_library_save(&b, "Week plan", Some("Week plan.layout")), Ok("Week plan.layout".to_string()));
    assert_eq!(lyt_library_read("Week plan.layout").unwrap().nodes, b.nodes);
    assert_eq!(lyt_library_save(&b, "Weekly", Some("Week plan.layout")), Ok("Weekly.layout".to_string()));
    assert_eq!(lyt_library_list().iter().map(|e| e.name.clone()).collect::<Vec<_>>(), vec!["Weekly".to_string()]);
    // Rename, then a rename of the case alone.
    assert_eq!(lyt_library_rename("Weekly.layout", "Renamed"), Ok("Renamed.layout".to_string()));
    assert_eq!(lyt_library_read("Renamed.layout").unwrap().name(), "Renamed");
    assert_eq!(lyt_library_rename("Renamed.layout", "renamed"), Ok("renamed.layout".to_string()));
    let l = lyt_library_list();
    assert_eq!(l.len(), 1);
    assert_eq!(lyt_library_read(&l[0].file).unwrap().name(), "renamed");
    assert_eq!(lyt_library_save(&a, "Other", None), Ok("Other.layout".to_string()));
    assert_eq!(lyt_library_rename("Other.layout", "RENAMED"), Err(LytSaveErr::Exists));
    assert_eq!(lyt_library_rename("Other.layout", "no/slash"), Err(LytSaveErr::Name));
    assert_eq!(lyt_library_rename("Gone.layout", "Fine"), Err(LytSaveErr::Write));

    // Hidden and other files are not listed; files that do not read are, with why; the order ignores case.
    let dir = lyt_library_dir();
    lyt_last_set(&a);
    std::fs::write(format!("{dir}/.hidden.layout"), lyt_write(&a)).unwrap();
    std::fs::write(format!("{dir}/notes.txt"), b"x").unwrap();
    std::fs::write(format!("{dir}/broken.layout"), b"garbage").unwrap();
    std::fs::write(format!("{dir}/Newer.layout"), b"grimoire-layout 2\nroot=1\n").unwrap();
    std::fs::write(format!("{dir}/Needs.layout"), b"grimoire-layout 1\nneed=holograms\nroot=1\nn.1=blank\n").unwrap();
    std::fs::write(format!("{dir}/Huge.layout"), vec![b'#'; LYT_FILE_MAX + 1]).unwrap();
    std::fs::create_dir_all(format!("{dir}/Folder.layout")).unwrap();
    let l = lyt_library_list();
    let got: Vec<(&str, Option<LytErr>)> = l.iter().map(|e| (e.name.as_str(), e.bad)).collect();
    assert_eq!(
        got,
        vec![
            ("broken", Some(LytErr::Header)),
            ("Huge", Some(LytErr::TooBig)),
            ("Needs", Some(LytErr::Newer)),
            ("Newer", Some(LytErr::Major(2))),
            ("Other", None),
            ("renamed", None),
        ]
    );
    // A file that does not read is renamed as it is.
    assert_eq!(lyt_library_rename("broken.layout", "Still broken"), Ok("Still broken.layout".to_string()));
    assert_eq!(std::fs::read(format!("{dir}/Still broken.layout")).unwrap(), b"garbage");
    assert!(lyt_library_delete("Still broken.layout"));
    assert!(!lyt_library_delete("Still broken.layout"));
    assert!(!lyt_library_delete(".last.layout") && !lyt_library_delete("../x.layout") && !lyt_library_delete("notes.txt"));
    assert_eq!(lyt_library_read("../layouts/Other.layout"), Err(LytErr::Header));
    assert_eq!(lyt_library_read("Huge.layout"), Err(LytErr::TooBig));

    // The last layout used and the draft.
    assert_eq!(lyt_last_get(), Some(a.clone()));
    assert_eq!(lyt_draft_get(), None);
    lyt_draft_set(Some(&b));
    assert_eq!(lyt_draft_get(), Some(b.clone()));
    lyt_draft_set(None);
    assert_eq!(lyt_draft_get(), None);
    assert!(!std::path::Path::new(&format!("{dir}/.draft.layout")).exists());
    lyt_last_set(&b);
    assert_eq!(lyt_last_get(), Some(b.clone()));

    // Full: LYT_LIBRARY_MAX files; replacing one still works.
    let n = lyt_library_list().len();
    for i in n..LYT_LIBRARY_MAX {
        std::fs::write(format!("{dir}/Filler {i:03}.layout"), lyt_write(&a)).unwrap();
    }
    assert_eq!(lyt_library_list().len(), LYT_LIBRARY_MAX);
    assert_eq!(lyt_library_save(&a, "One more", None), Err(LytSaveErr::Full));
    assert_eq!(lyt_library_save(&b, "Other", Some("Other.layout")), Ok("Other.layout".to_string()));
    std::fs::write(format!("{dir}/Zzz.layout"), lyt_write(&a)).unwrap();
    assert_eq!(lyt_library_list().len(), LYT_LIBRARY_MAX, "at most LYT_LIBRARY_MAX listed");
    std::fs::remove_dir_all(root).unwrap();
}

// ---- presets ----

/// The page sizes every preset must fit: Scribe, Manta, Nomad (227 dpi) and a Scribe turned sideways.
const SIZES: [(i32, i32, f32); 4] = [(1860, 2480, 300.0), (1920, 2560, 300.0), (1404, 1872, 227.0), (2480, 1860, 300.0)];

/// A planner page's bindings for a preset made for `kind` (planner.rs writes these).
fn planner_vars(kind: &str) -> LytVars {
    let date = match kind {
        "index" => None,
        "year" => Some("2027-01-01"),
        "month" => Some("2027-02-01"),
        "week" => Some("2027-03-01"),
        "day" => Some("2027-03-04"),
        _ => None,
    };
    let mut v = vars(&[("unit", kind), ("start", "2027-01"), ("months", "12")]);
    if let Some(d) = date {
        v.set("date", d);
    }
    v
}

// The presets: 21 general ones then 6 planner ones, each id and key its own, each text canonical with lang=en,
// passing lyt_check, every key one the registry defines and every value one it takes; each has a label, and
// lyt_preset bakes it with its name. No region is cramped on any of the four page sizes, undated and dated (the
// planner ones with the bindings a planner gives). Songwriting's music is a custom music paper. Each preset's
// recipe is printed (for the lane's report).
#[test]
fn the_presets() {
    let all = lyt_presets();
    assert_eq!(all.len(), 27);
    assert_eq!(all.iter().filter(|p| p.planner.is_none()).count(), 21);
    assert!(all[..21].iter().all(|p| p.planner.is_none()));
    let kinds: Vec<&str> = all[21..].iter().map(|p| p.planner.unwrap()).collect();
    assert_eq!(kinds, PLANNER_KINDS.to_vec());
    let mut keys = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    for p in all {
        assert!(ids.insert(p.id), "{} twice", p.id);
        assert!(!p.label.is_empty());
        let d = lyt_parse(p.text.as_bytes()).unwrap_or_else(|e| panic!("{}: {e:?}", p.id));
        assert_eq!(lyt_check(&d), Ok(()), "{}", p.id);
        assert_eq!(lyt_write(&d), p.text, "{}: canonical", p.id);
        assert_eq!(d.head("lang"), Some("en"));
        assert_eq!(d.name(), p.label);
        assert!(!lyt_newer(&d));
        assert!(keys.insert(lyt_key(&d)), "{}: a key twice", p.id);
        for n in &d.nodes {
            assert!(n.is_container() || lyt_block(&n.word).is_some(), "{}: n.{} {}", p.id, n.id, n.word);
            for (k, v) in &n.params {
                let def = lyt_param_def(&n.word, k).unwrap_or_else(|| panic!("{}: n.{}.{} is no key of {}", p.id, n.id, k, n.word));
                assert!(lyt_param_valid(&def.ty, v), "{}: n.{}.{}={}", p.id, n.id, k, v);
            }
        }
        let baked = lyt_preset(p.id).unwrap();
        assert_eq!(baked.name(), p.label);
        assert!(baked.head("names.month").is_some() && baked.head("fmt.day").is_some());
        assert_eq!(lyt_recipe(&baked), lyt_recipe(&d));
        let dated = match p.planner {
            Some(k) => vec![planner_vars(k)],
            None => vec![LytVars::default(), vars(&[("date", "2027-02-28")]), vars(&[("date", "2028-02-29")])],
        };
        for (w, h, dpi) in SIZES {
            for v in &dated {
                let g = lyt_solve(&baked, v, w, h, dpi);
                assert!(!g.boxes.is_empty());
                assert!(g.cramped.is_empty(), "{} at {w}x{h}@{dpi} {:?}: cramped {:?}", p.id, v.pairs, g.cramped);
            }
        }
        eprintln!("preset {:<14} {}", p.id, lyt_recipe(&d));
    }
    assert!(lyt_preset("nope").is_none());
    // Songwriting's music.
    let song = lyt_preset("songwriting").unwrap();
    let staff = song.nodes.iter().find(|n| n.word == "paper" && n.param("fit") == Some("page")).unwrap();
    let k = staff.param("kind").unwrap();
    assert_eq!(lyt_param(&song, staff.id, "kind"), k, "read as written, not as the default");
    let k = PaperKind(k.parse().unwrap());
    assert!(paper_is_custom(k) && paper_is_known(k));
    let mut m = MusicLayout { systems: 2, n: 3, ..Default::default() };
    m.part[..3].copy_from_slice(&[PART_TREBLE, PART_LYRICS, PART_TAB6]);
    assert_eq!(k, music_encode(&m));
    // The planner ones have the link slots DESIGN 1.5 counts: tabs everywhere, the year's months linked by their days
    // and titles (no week numbers), the month's by days and week numbers (no title), arrows on month, week and day
    // headings, the week's heading to its month, the day's to its week, the week's day cells.
    let get = |id: &str| lyt_parse(lyt_presets().iter().find(|p| p.id == id).unwrap().text.as_bytes()).unwrap();
    for p in &all[21..] {
        assert_eq!(get(p.id).nodes.iter().filter(|n| n.word == "tabs").count(), 1, "{}", p.id);
    }
    // The centered ones (#527), after Daily: a center (role=center) of plain or ruled paper in its frame, on dots,
    // quatrefoils or nothing; 80% both ways, or fixed 12 mm margins.
    assert_eq!(all[1..4].iter().map(|p| p.id).collect::<Vec<_>>(), ["centered-dots", "folio", "bordered"]);
    for (id, back, frame, size) in [
        ("centered-dots", Some(LytPattern::Paper(PAPER_DOTS)), "thin", "80%"),
        ("folio", Some(LytPattern::Motif(LytMotif::Quatrefoil)), "ornate", "80%"),
        ("bordered", None, "double", "custom"),
    ] {
        let d = lyt_preset(id).unwrap();
        let f = lyt_frame_of(&d).unwrap_or_else(|| panic!("{id}: not centered"));
        assert_eq!(lyt_back(&d).map(|b| b.pattern), back, "{id}");
        assert_eq!(lyt_param(&d, f.center, "frame"), frame, "{id}");
        assert_eq!(lyt_frame_size_name(&d, W, H, DPI), size, "{id}");
    }
    assert_eq!(lyt_back(&lyt_preset("folio").unwrap()).map(|b| b.weight), Some(0));
    let words = |d: &LytDoc, w: &str| d.nodes.iter().filter(|n| n.word == w).cloned().collect::<Vec<_>>();
    let y = get("planner-year");
    assert_eq!(words(&y, "month")[0].params, vec![("link".into(), "1".into()), ("weeknum".into(), "0".into())]);
    assert_eq!(words(&y, "repeat")[0].param("link"), None);
    let mo = get("planner-month");
    assert_eq!((words(&mo, "month")[0].param("title"), words(&mo, "heading")[0].param("arrows")), (Some("0"), Some("1")));
    let wk = get("planner-week");
    assert_eq!((words(&wk, "heading")[0].param("link"), words(&wk, "repeat")[0].param("link")), (Some("month"), Some("1")));
    let dy = get("planner-day");
    assert_eq!((words(&dy, "heading")[0].param("link"), words(&dy, "heading")[0].param("arrows")), (Some("week"), Some("1")));
}

// A preset baked in Spanish prints Spanish: its name, captions and headings, and the month and weekday names.
#[test]
fn presets_in_the_language_in_use() {
    assert!(i18n_set("es"));
    let d = lyt_preset("daily").unwrap();
    assert_eq!(d.name(), "Diario");
    assert_eq!(d.head("lang"), Some("es"));
    let texts: Vec<&str> = d.nodes.iter().filter_map(|n| n.param("text")).collect();
    assert!(texts.contains(&"Tareas") && texts.contains(&"3 prioridades"), "{texts:?}");
    let v = vars(&[("date", "2027-01-04")]);
    assert_eq!(lyt_format(&d, &v, "fmt.day"), "lunes, 4 de enero de 2027");
    let idx = lyt_preset("planner-index").unwrap();
    assert!(idx.nodes.iter().any(|n| n.param("text") == Some("Agenda {year}")));
    let k = lyt_preset("kanban").unwrap();
    let caps: Vec<&str> = k.nodes.iter().filter_map(|n| n.param("caption")).collect();
    assert_eq!(caps, vec!["Por hacer", "En curso", "Hecho"]);
    assert!(i18n_set("en"));
    assert_eq!(lyt_preset("daily").unwrap().name(), "Daily");
}
