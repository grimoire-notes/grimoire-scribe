//! Handwriting read for Find (issue #595): the text of every page, read in the background by the recognizer
//! installed (hwrpkg.rs) and kept beside the page, and the search that finds it.
//!
//! A page's text is `<notebook>/.ink-index/p<pid>.txt`, beside the page's previews (`.page-previews/`):
//!
//! ```text
//! grimoire-ink-text 1
//! page <the page file: inode:size:mtime:mtime_nsec>
//! reader <the recognizer: id version digest feature-spec> <READING>
//! <x0> <y0> <x1> <y1>\t<a line's text>
//! ...
//! ```
//!
//! one line of text per line of writing the page reader found (hwrpage.rs), top to bottom, with its box in page
//! pixels. A line the network names with little confidence is a drawing and has none (hwrread::DRAWING_FLOOR): its
//! letters are guesses, and Find would offer them. A page whose file, recognizer or READING is no longer the one its
//! text says is read again; a page that has no text file has not been read. The job (BgKind::ReadInk) reads in the background child, a slice at a time, the
//! pages of one notebook or of all of them, and stops with Grimoire.

use crate::hwr::{features, Pt};
use crate::hwrpage::{segment, writing_ink};
use crate::hwrpkg::{recognizer_active, recognizer_load, Recognizer};
use crate::hwrread::{confidence, Reader, DRAWING_FLOOR};
use crate::prelude::*;
use std::os::unix::fs::MetadataExt;

/// The folder of a notebook's page texts.
pub const INK_INDEX_DIR: &str = ".ink-index";
const MAGIC: &str = "grimoire-ink-text 1";
/// How a page is read, beside the recognizer it is read with: raised whenever the same ink would read otherwise
/// (what hwrpage.rs takes for writing and for a line, what is left out here), so the pages read before are read
/// again. 2: long straight strokes and drawings left out; a text with no number is from before them.
const READING: u32 = 2;
/// A run's time, by the machine's clock: then it ends CODE_MORE and is queued again behind whatever ranks higher.
pub const READ_SLICE_MS: u32 = 20_000;
pub const CODE_MORE: i32 = 3;
/// A page text file is read whole up to this.
const TEXT_FILE_MAX: usize = 256 * 1024;
/// Lines of writing a page is read for at most (the rest of a page denser than any written by hand is left).
const LINES_MAX: usize = 400;

/// A line of a page's text: its box (x0, y0, x1, y1 in page pixels) and what it reads.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub bbox: [i32; 4],
    pub text: String,
}

/// A page file's identity, as its text records it: what changes when the page is written.
fn page_stamp(path: &str) -> Option<String> {
    let st = std::fs::metadata(path).ok()?;
    Some(format!("{}:{}:{}:{}", st.ino(), st.size(), st.mtime(), st.mtime_nsec()))
}

/// The text of a page as its file has it: (page stamp, reader stamp, lines), None when there is none or it does not
/// read.
pub fn page_text_parse(data: &[u8]) -> Option<(String, String, Vec<TextLine>)> {
    let text = std::str::from_utf8(data).ok()?;
    let mut lines = text.split('\n');
    if lines.next()? != MAGIC {
        return None;
    }
    let page = lines.next()?.strip_prefix("page ")?.to_string();
    let reader = lines.next()?.strip_prefix("reader ")?.to_string();
    let mut out = Vec::new();
    for l in lines.filter(|l| !l.is_empty()) {
        let (b, t) = l.split_once('\t')?;
        let v: Vec<i32> = b.split(' ').map(|x| x.parse().ok()).collect::<Option<Vec<_>>>()?;
        if v.len() != 4 {
            return None;
        }
        out.push(TextLine { bbox: [v[0], v[1], v[2], v[3]], text: t.to_string() });
    }
    Some((page, reader, out))
}

fn page_text_serialize(page: &str, reader: &str, lines: &[TextLine]) -> Vec<u8> {
    let mut s = format!("{MAGIC}\npage {page}\nreader {reader}\n");
    for l in lines {
        let t: String = l.text.chars().map(|c| if c == '\n' || c == '\t' { ' ' } else { c }).collect();
        s.push_str(&format!("{} {} {} {}\t{t}\n", l.bbox[0], l.bbox[1], l.bbox[2], l.bbox[3]));
    }
    s.into_bytes()
}

/// What the texts read now are stamped with (their `reader` line): the recognizer and READING.
fn reader_stamp(r: &Recognizer) -> String {
    format!("{} {READING}", r.stamp())
}

/// A page read: its writing (the ink erasing hid left out) found as lines, each line's ink read by the network and
/// the reader. Drawings (DRAWING_FLOOR) and lines that read as nothing are left out.
pub fn read_page_text(r: &Recognizer, reader: &Reader, p: &Page, dpi: f32) -> Vec<TextLine> {
    let mut drop = vec![false; p.strokes.len()];
    page_droppable(p, dpi, &mut drop);
    let ink = writing_ink(p, Some(&drop));
    let mut out = Vec::new();
    for line in segment(&ink).into_iter().take(LINES_MAX) {
        let strokes: Vec<&[Pt]> = line.iter().map(|&j| ink[j].as_slice()).collect();
        let x = features(&strokes, None);
        if x.is_empty() || r.model.frames(x.len()) == 0 {
            continue;
        }
        let logp: Vec<f64> = r.model.run(&x).into_iter().map(f64::from).collect();
        if confidence(&logp, r.model.n_out) < DRAWING_FLOOR {
            continue;
        }
        let text = reader.read(&logp).split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for s in &strokes {
            for q in s.iter() {
                b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
            }
        }
        out.push(TextLine { bbox: [b[0].floor() as i32, b[1].floor() as i32, b[2].ceil() as i32, b[3].ceil() as i32], text });
    }
    out
}

fn real_now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// What one notebook's pass did: pages read, and whether its time ran out first.
fn read_notebook(id: &str, r: &Recognizer, reader: &Reader, stamp: &str, until: u64) -> (u32, bool) {
    let mut nb = NotebookInfo::default();
    let mut dir = String::new();
    if store_load_info(id, &mut nb) != 0 || store_notebook_dir(id, &mut dir, 600) != 0 {
        return (0, false);
    }
    let index = format!("{dir}/{INK_INDEX_DIR}");
    let mut read = 0;
    for (i, &pid) in nb.page_ids.iter().enumerate() {
        let Some(page) = page_stamp(&format!("{dir}/p{pid}.qpg")) else { continue };
        let path = format!("{index}/p{pid}.txt");
        let current = read_file_max(&path, TEXT_FILE_MAX)
            .and_then(|d| page_text_parse(&d))
            .is_some_and(|(pg, rd, _)| pg == page && rd == stamp);
        if current {
            continue;
        }
        if real_now_ms() >= until {
            return (read, true);
        }
        let mut p: Option<Box<Page>> = None;
        if store_read_page(&nb, i as i32, &mut p) != 0 {
            continue;
        }
        let Some(p) = p else { continue };
        // (erased ink at the dpi the strokes were read at, as compaction checks it: bgwork_compact.rs)
        let lines = read_page_text(r, reader, &p, store_dpi());
        // (the notebook's own folder only: one gone to the trash meanwhile is not made again)
        if std::fs::metadata(&dir).is_err() {
            return (read, false);
        }
        let _ = std::fs::create_dir(&index);
        if write_file_atomic(&path, &page_text_serialize(&page, stamp, &lines)) == 0 {
            read += 1;
        }
    }
    // (the texts of pages no longer in the notebook go)
    if let Ok(rd) = std::fs::read_dir(&index) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let pid = name.strip_prefix('p').and_then(|n| n.strip_suffix(".txt")).and_then(|n| n.parse::<u32>().ok());
            if pid.is_some_and(|pid| !nb.page_ids.contains(&pid)) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    (read, false)
}

/// The job (BgKind::ReadInk, in the background child): the pages of notebook `id`, or of every notebook when it is
/// empty, whose text is missing or not current, read with the recognizer installed. 0 when done (or there is no
/// recognizer), CODE_MORE when its time ran out with pages left, -1 when the recognizer does not load.
pub fn bg_read_ink(id: &str, dpi: f32) -> i32 {
    let _ = dpi; // (the pages' erased ink is checked at store_dpi(), as compaction checks it)
    let Some(active) = recognizer_active() else { return 0 };
    let r = match recognizer_load(&active.id) {
        Ok(r) => r,
        Err(e) => {
            qlog!("hwr: %s does not load: %s", &active.id, &e);
            return -1;
        }
    };
    let reader = match Reader::new(r.lm.as_ref(), &r.model.alphabet) {
        Ok(rd) => rd,
        Err(e) => {
            qlog!("hwr: %s cannot be read with: %s", &active.id, &e);
            return -1;
        }
    };
    let stamp = reader_stamp(&r);
    let until = real_now_ms() + READ_SLICE_MS as u64;
    let ids: Vec<String> = if id.is_empty() {
        let mut all = Vec::new();
        store_list(&mut all);
        all.iter().map(|nb| nb.id.as_str().to_string()).collect()
    } else {
        vec![id.to_string()]
    };
    let mut total = 0;
    for nb in &ids {
        let (n, more) = read_notebook(nb, &r, &reader, &stamp, until);
        total += n;
        if more {
            qlog!("hwr: %d page(s) read, more left", total as i32);
            return CODE_MORE;
        }
    }
    if total > 0 {
        qlog!("hwr: %d page(s) read", total as i32);
    }
    0
}

/// Queues the reading of a notebook's pages (or of every notebook's, `id` None) when a recognizer is installed.
pub fn hwr_queue_reading(id: Option<&str>, dpi: f32) {
    if recognizer_active().is_some() {
        bg_queue(BgKind::ReadInk, Some(id.unwrap_or("")), None, dpi, false);
    }
}

/// A page whose text has what was searched for: its index in the notebook, and the line that has it.
#[derive(Clone, Debug, PartialEq)]
pub struct TextHit {
    pub page: i32,
    pub line: TextLine,
}

/// The lowercase letters and digits of a text with single spaces between its words, for a match that minds neither
/// capitals nor marks.
pub fn fold(s: &str) -> String {
    let mut out = String::new();
    for w in s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(w.chars().flat_map(char::to_lowercase));
    }
    out
}

/// Every line of a notebook's read pages, in page order: the page's index, the line's text and its folded form
/// (`fold`), for a search typed letter by letter that reads the files once.
pub fn ink_text_lines(nb: &NotebookInfo) -> Vec<(i32, String, String)> {
    let mut dir = String::new();
    if store_notebook_dir(nb.id.as_str(), &mut dir, 600) != 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, &pid) in nb.page_ids.iter().enumerate() {
        let Some(data) = read_file_max(&format!("{dir}/{INK_INDEX_DIR}/p{pid}.txt"), TEXT_FILE_MAX) else { continue };
        let Some((_, _, lines)) = page_text_parse(&data) else { continue };
        for l in lines {
            let f = fold(&l.text);
            out.push((i as i32, l.text, f));
        }
    }
    out
}

/// The lines of a notebook's read pages that have `query` (capitals and marks ignored), in page order, at most
/// `max`. Pages not read yet are not searched.
pub fn ink_text_search(nb: &NotebookInfo, query: &str, max: usize) -> Vec<TextHit> {
    let q = fold(query);
    let mut dir = String::new();
    if q.is_empty() || store_notebook_dir(nb.id.as_str(), &mut dir, 600) != 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, &pid) in nb.page_ids.iter().enumerate() {
        let Some(data) = read_file_max(&format!("{dir}/{INK_INDEX_DIR}/p{pid}.txt"), TEXT_FILE_MAX) else { continue };
        let Some((_, _, lines)) = page_text_parse(&data) else { continue };
        for l in lines {
            if fold(&l.text).contains(&q) {
                out.push(TextHit { page: i as i32, line: l });
                if out.len() >= max {
                    return out;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_text_reads_back_as_written() {
        let lines = vec![
            TextLine { bbox: [10, 20, 300, 60], text: "Buy milk".into() },
            TextLine { bbox: [12, 80, 410, 130], text: "call the\tdentist".into() },
        ];
        let data = page_text_serialize("1:2:3:4", "org.example.hwr 1.0.0 abcd 1", &lines);
        let (page, reader, back) = page_text_parse(&data).expect("reads");
        assert_eq!((page.as_str(), reader.as_str()), ("1:2:3:4", "org.example.hwr 1.0.0 abcd 1"));
        assert_eq!(back[0], lines[0]);
        assert_eq!(back[1].text, "call the dentist", "a tab in the text is a space");
        assert!(page_text_parse(b"grimoire-ink-text 2\npage a\nreader b\n").is_none(), "another format");
        assert!(page_text_parse(b"grimoire-ink-text 1\npage a\nreader b\n1 2 3\tx\n").is_none(), "a box short");
    }

    #[test]
    fn a_search_minds_neither_capitals_nor_marks() {
        assert_eq!(fold("Don't  forget: MILK!"), "don t forget milk");
        assert!(fold("Call the dentist, then Sam.").contains(&fold("dentist then")));
        assert!(fold("a b").is_empty() == false);
    }

    /// A page of two lines of three made-up words, written left to right and line after line.
    fn two_lines() -> Page {
        let mut p = Page { w: 1404, h: 1872, ..Default::default() };
        for (k, y) in [300.0f32, 500.0].into_iter().enumerate() {
            for w in 0..3 {
                let mut s = Stroke { tool: TOOL_BALLPOINT, ..Default::default() };
                for i in 0..40 {
                    let x = 100.0 + w as f32 * 260.0 + i as f32 * 5.0;
                    let yy = y + 30.0 * ((i as f32) * 0.7).sin();
                    s.pts.push(PenSample { x, y: yy, pressure: 0.5, t_ms: (k * 1000 + w * 100 + i) as u32, ..Default::default() });
                }
                p.strokes.push(Box::new(s));
            }
        }
        p
    }

    #[test]
    fn the_job_reads_what_changed_and_find_reads_it_back() {
        let root = std::env::temp_dir().join(format!("grimoire-hwrindex-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(store_init(root.to_str().unwrap()), 0);
        let mut nb = NotebookInfo::default();
        assert_eq!(store_create("Test", "", PaperKind::default(), &mut nb), 0);
        assert_eq!(store_save_page(&nb, 0, &two_lines()), 0);
        assert_eq!(bg_read_ink("", 300.0), 0, "no recognizer: nothing to do");
        let mut dir = String::new();
        store_notebook_dir(nb.id.as_str(), &mut dir, 600);
        let text = format!("{dir}/{INK_INDEX_DIR}/p{}.txt", nb.page_ids[0]);
        assert!(std::fs::metadata(&text).is_err());

        let tiny: &[u8] = include_bytes!("../../tools/hwr/fixtures/tiny/model.bin");
        let m = format!(
            "name: Tiny\nid: org.example.tiny\nversion: 1.0.0\ntype: recognizer\nauthor: Grimoire\nplatforms: [all]\n\
             artifact:\n  path: model.bin\n  sha256: {}\n  size: {}\n",
            crate::sha256::sha256_of(tiny),
            tiny.len()
        );
        crate::hwrpkg::recognizer_package_install(&m, tiny, "").unwrap();
        assert_eq!(bg_read_ink("", 300.0), 0);
        let first = std::fs::read(&text).expect("the page's text is written");
        let (page, reader, _) = page_text_parse(&first).unwrap();
        assert!(reader.starts_with("org.example.tiny 1.0.0 "));
        assert!(reader.ends_with(&format!(" {} {READING}", crate::hwr::SPEC_VERSION)));
        assert_eq!(Some(page), page_stamp(&format!("{dir}/p{}.qpg", nb.page_ids[0])));
        let before = std::fs::metadata(&text).unwrap().modified().unwrap();
        assert_eq!(bg_read_ink(nb.id.as_str(), 300.0), 0);
        assert_eq!(std::fs::metadata(&text).unwrap().modified().unwrap(), before, "a current page is not read again");

        // a text Find reads (the tiny model's reading is nonsense; one written by hand stands for a real one)
        let line = TextLine { bbox: [100, 270, 720, 330], text: "Call the Dentist".into() };
        let stamp = page_stamp(&format!("{dir}/p{}.qpg", nb.page_ids[0])).unwrap();
        write_file_atomic(&text, &page_text_serialize(&stamp, &reader, &[line.clone()]));
        assert_eq!(ink_text_search(&nb, "the dentist", 5), vec![TextHit { page: 0, line: line.clone() }]);
        assert!(ink_text_search(&nb, "doctor", 5).is_empty());
        assert_eq!(ink_text_lines(&nb).len(), 1);

        // a page read before the drawings were left out (a stamp with no READING) is read again, once
        let old = reader.strip_suffix(&format!(" {READING}")).unwrap();
        write_file_atomic(&text, &page_text_serialize(&stamp, old, &[line.clone()]));
        assert_eq!(bg_read_ink(nb.id.as_str(), 300.0), 0);
        assert_eq!(std::fs::read(&text).unwrap(), first, "what it had is gone, the tiny model being sure of nothing");
        assert!(ink_text_search(&nb, "the dentist", 5).is_empty());

        // a page no longer in the notebook takes its text with it
        let gone = format!("{dir}/{INK_INDEX_DIR}/p999999.txt");
        std::fs::write(&gone, b"x").unwrap();
        assert_eq!(bg_read_ink(nb.id.as_str(), 300.0), 0);
        assert!(std::fs::metadata(&gone).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The fixture's tiny random model, which is sure of nothing, with this much added to its output for "a": the
    /// more, the surer it reads "a" everywhere.
    fn sure_of_a(more: f32) -> Recognizer {
        let mut blob = include_bytes!("../../tools/hwr/fixtures/tiny/model.bin").to_vec();
        let symbol = 1 + (b'a' - b' ') as usize;
        // (the outputs' biases are the last weights, with the word list after them)
        let at = blob.len() - "the\nand\nof\n".len() - 4 * (96 - symbol);
        let b = f32::from_le_bytes(blob[at..at + 4].try_into().unwrap());
        blob[at..at + 4].copy_from_slice(&(b + more).to_le_bytes());
        Recognizer { it: WidgetInstall::default(), model: crate::hwr::Model::parse(&blob).unwrap(), lm: None }
    }

    #[test]
    fn a_line_the_network_is_unsure_of_is_a_drawing() {
        let p = two_lines();
        let ink = writing_ink(&p, None);
        let found = segment(&ink);
        assert_eq!(found.len(), 2);
        let (mut kept, mut left) = (0, 0);
        for more in (0..=40).map(|k| k as f32 * 0.25) {
            let r = sure_of_a(more);
            let reader = Reader::new(None, &r.model.alphabet).unwrap();
            let sure: Vec<f64> = found
                .iter()
                .map(|l| {
                    let strokes: Vec<&[Pt]> = l.iter().map(|&j| ink[j].as_slice()).collect();
                    let logp: Vec<f64> = r.model.run(&features(&strokes, None)).into_iter().map(f64::from).collect();
                    confidence(&logp, r.model.n_out)
                })
                .collect();
            let lines = read_page_text(&r, &reader, &p, 300.0);
            assert_eq!(lines.len(), sure.iter().filter(|&&s| s >= DRAWING_FLOOR).count(), "{more} more: {sure:?}");
            for l in &lines {
                assert!(l.bbox[0] >= 100 && l.bbox[2] <= 100 + 2 * 260 + 200 && l.bbox[1] < l.bbox[3]);
            }
            kept += lines.len();
            left += found.len() - lines.len();
        }
        assert!(kept > 0 && left > 0, "either side of the floor: {kept} lines kept, {left} left out");
    }

    #[test]
    fn a_strike_through_a_line_is_not_read() {
        let r = sure_of_a(20.0);
        let reader = Reader::new(None, &r.model.alphabet).unwrap();
        let mut p = two_lines();
        let clean = read_page_text(&r, &reader, &p, 300.0);
        assert_eq!(clean.len(), 2);
        let mut s = Stroke { tool: TOOL_BALLPOINT, ..Default::default() };
        for i in 0..40 {
            s.pts.push(PenSample { x: 80.0 + i as f32 * 18.0, y: 300.0, pressure: 0.5, t_ms: 5000 + i, ..Default::default() });
        }
        p.strokes.push(Box::new(s));
        assert_eq!(read_page_text(&r, &reader, &p, 300.0), clean, "the page's lines and boxes as without it");
    }
}
