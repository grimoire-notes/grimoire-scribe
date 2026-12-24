//! Handwriting read for Find (issue #595): the text of every page, read in the background by the recognizer
//! installed (hwrpkg.rs) and kept beside the page, and the search that finds it.
//!
//! A page's text is `<notebook>/.ink-index/p<pid>.txt`, beside the page's previews (`.page-previews/`):
//!
//! ```text
//! grimoire-ink-text 1
//! page <the page file's stamp: filestamp.rs, 16 hex digits>
//! reader <the recognizer: id version digest feature-spec> <READING>
//! <x0> <y0> <x1> <y1>\t<a line's text>
//! ...
//! ```
//!
//! one line of text per line of writing the page reader found (hwrpage.rs), top to bottom, with its box in page
//! pixels. A line the network names with little confidence is a drawing and has none (hwrread::DRAWING_FLOOR): its
//! letters are guesses, and Find would offer them. A page whose file, recognizer or READING is no longer the one its
//! text says is read again; a page that has no text file has not been read. The job (BgKind::ReadInk) reads in the
//! background child, a slice at a time, the pages of one notebook or of all of them, and stops with Grimoire. Before a
//! page it writes that its reading began (BEGUN, after READING, over the lines the text had), so a page that ends the
//! child is read after the others the next time (`unread`).

use crate::filestamp::{file_stamp, stamp_holds, stamp_settled, STAMP_NEAR_S};
use crate::hwr::{features, Pt};
use crate::hwrpage::{segment, writing_ink_at};
use crate::hwrpkg::{recognizer_active, recognizer_load, Recognizer};
use crate::hwrread::{confidence, Reader, DRAWING_FLOOR};
use crate::hwrselect::{ink_line_foot, InkLine};
use crate::prelude::*;
use std::os::unix::fs::MetadataExt;

/// The folder of a notebook's page texts.
pub const INK_INDEX_DIR: &str = ".ink-index";
const MAGIC: &str = "grimoire-ink-text 1";
/// How a page is read, beside the recognizer it is read with: raised whenever the same ink would read otherwise
/// (what hwrpage.rs takes for writing and for a line, what is left out here), so the pages read before are read
/// again. 2: long straight strokes and drawings left out; a text with no number is from before them.
const READING: u32 = 2;
/// After the reader's stamp in the text of a page whose reading began and has not ended: read again, after the others.
const BEGUN: &str = " begun";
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

/// A page file's stamp, None when there is no file.
fn page_stamp(path: &str) -> Option<u64> {
    Some(file_stamp(path)).filter(|&s| s != 0)
}

/// Whether the page a text says it is of (its `page` line) is the page file's at stamp `now`. (A text of before 2.5
/// names the file another way: it is of none.)
fn is_of(page: &str, now: u64) -> bool {
    page.len() == 16 && u64::from_str_radix(page, 16).is_ok_and(|kept| stamp_holds(kept, now))
}

/// The stamp of a page about to be read, which takes seconds: one saved a moment ago (this job runs as a notebook is
/// left) is given the time to settle first, or its text would hold for nothing and the page be read twice.
fn settled_page_stamp(path: &str) -> Option<u64> {
    let mut stamp = page_stamp(path)?;
    for _ in 0..STAMP_NEAR_S * 10 {
        if stamp_settled(stamp) {
            break;
        }
        sleep_ms(100);
        stamp = page_stamp(path)?;
    }
    Some(stamp)
}

/// Whether a page file can be read at all: false for one that is there and gives nothing (a storage error, or no
/// memory for it under the child's cap). One too heavy to show counts as read, being blank whenever it is opened.
fn page_reads(path: &str) -> bool {
    read_file_max(path, PAGE_FILE_MAX).is_some() || crate::store::page_file_oversize(path)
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

fn page_text_serialize(page: u64, reader: &str, lines: &[TextLine]) -> Vec<u8> {
    let mut s = format!("{MAGIC}\npage {page:016x}\nreader {reader}\n");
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

// Tests: a page's reading ends the run where it is, as the caps on a child do (childcaps.rs).
#[cfg(test)]
thread_local! {
    static ENDS_IN_PAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A page read: its writing (the ink erasing hid left out) found as lines, each line's ink read by the network and
/// the reader. Drawings (DRAWING_FLOOR) and lines that read as nothing are left out.
pub fn read_page_text(r: &Recognizer, reader: &Reader, p: &Page, dpi: f32) -> Vec<TextLine> {
    #[cfg(test)]
    if ENDS_IN_PAGE.with(|c| c.get()) {
        panic!("a test ends the run here");
    }
    let mut drop = vec![false; p.strokes.len()];
    page_droppable(p, dpi, &mut drop);
    read_ink_lines(r, reader, &writing_ink_at(p, Some(&drop))).into_iter().map(|l| TextLine { bbox: l.bbox, text: l.text }).collect()
}

/// The lines of the ink given, each read by the network and the reader: the same of a page and of a selection.
pub fn read_ink_lines(r: &Recognizer, reader: &Reader, ink: &[(usize, Vec<Pt>)]) -> Vec<InkLine> {
    ink_lines_of(ink, |strokes| {
        let x = features(strokes, None);
        if x.is_empty() || r.model.frames(x.len()) == 0 {
            return None;
        }
        let logp: Vec<f64> = r.model.run(&x).into_iter().map(f64::from).collect();
        if confidence(&logp, r.model.n_out) < DRAWING_FLOOR {
            return None;
        }
        let text = reader.read(&logp).split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty()).then_some(text)
    })
}

/// The ink as lines, each with what `read` makes of its strokes (None: it is left out).
pub fn ink_lines_of(ink: &[(usize, Vec<Pt>)], mut read: impl FnMut(&[&[Pt]]) -> Option<String>) -> Vec<InkLine> {
    let pts: Vec<Vec<Pt>> = ink.iter().map(|s| s.1.clone()).collect();
    let mut out = Vec::new();
    for line in segment(&pts).into_iter().take(LINES_MAX) {
        let strokes: Vec<&[Pt]> = line.iter().map(|&j| pts[j].as_slice()).collect();
        let Some(text) = read(&strokes) else { continue };
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for s in &strokes {
            for q in s.iter() {
                b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
            }
        }
        let (foot, small) = ink_line_foot(&strokes);
        out.push(InkLine { bbox: [b[0].floor() as i32, b[1].floor() as i32, b[2].ceil() as i32, b[3].ceil() as i32], foot, small, strokes: line.iter().map(|&j| ink[j].0).collect(), text });
    }
    out
}

fn real_now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A notebook as the job goes through it.
struct Book {
    nb: NotebookInfo,
    dir: String,
    /// Its index did not take a page's text: its other pages wait for another run.
    shut: bool,
}

impl Book {
    /// None for a notebook with no folder, or whose index is a link: what is behind one is not Grimoire's to write
    /// or to take away (as the previews' sweep has it, store_cleanup_preview_work).
    fn new(nb: NotebookInfo) -> Option<Book> {
        let mut dir = String::new();
        if store_notebook_dir(nb.id.as_str(), &mut dir, 600) != 0 {
            return None;
        }
        let b = Book { nb, dir, shut: false };
        if std::fs::symlink_metadata(b.index()).is_ok_and(|m| !m.is_dir()) {
            qlog!("hwr: %s: its %s is no folder of its own, and is left alone", b.nb.id.as_str(), INK_INDEX_DIR);
            return None;
        }
        Some(b)
    }

    fn index(&self) -> String {
        format!("{}/{INK_INDEX_DIR}", self.dir)
    }

    fn page(&self, pid: u32) -> String {
        format!("{}/p{pid}.qpg", self.dir)
    }

    fn text_path(&self, pid: u32) -> String {
        format!("{}/p{pid}.txt", self.index())
    }

    fn text(&self, pid: u32) -> Option<(String, String, Vec<TextLine>)> {
        page_text_parse(&read_file_max(&self.text_path(pid), TEXT_FILE_MAX)?)
    }

    /// Writes a page's text; false when it was not kept. (In the notebook's own folder only: one gone to the trash
    /// meanwhile is not made again.)
    fn keep(&self, pid: u32, page: u64, reader: &str, lines: &[TextLine]) -> bool {
        let index = self.index();
        let _ = std::fs::create_dir(&index);
        std::fs::symlink_metadata(&index).is_ok_and(|m| m.is_dir())
            && write_file_atomic(&self.text_path(pid), &page_text_serialize(page, reader, lines)) == 0
    }

    /// The texts of pages no longer in the notebook go.
    fn sweep(&self) {
        let Ok(rd) = std::fs::read_dir(self.index()) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let pid = name.strip_prefix('p').and_then(|n| n.strip_suffix(".txt")).and_then(|n| n.parse::<u32>().ok());
            if pid.is_some_and(|pid| !self.nb.page_ids.contains(&pid)) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// The pages whose text is missing or not current, by their notebook's and their own place, in the order they are
/// read. First those this reader has not read, as they stand. Then those written on since, the last written last:
/// the page under the pen is saved every few seconds, and first it took every slice from the others. Last, those
/// whose reading began and never ended, the last begun last: a page that ends its reader each time (childcaps.rs)
/// holds back no other, not even one whose reader was only stopped.
fn unread(books: &[Book], stamp: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (b, book) in books.iter().enumerate() {
        for (i, &pid) in book.nb.page_ids.iter().enumerate() {
            let Some(page) = page_stamp(&book.page(pid)) else { continue };
            let (begun, changed) = match book.text(pid) {
                Some((pg, rd, _)) if rd == stamp && is_of(&pg, page) => continue,
                Some((_, rd, _)) => (rd.strip_suffix(BEGUN) == Some(stamp), rd == stamp),
                None => (false, false),
            };
            let since = match (begun, changed) {
                (true, _) => Some(book.text_path(pid)),
                (_, true) => Some(book.page(pid)),
                _ => None,
            };
            let since = since.and_then(|f| std::fs::metadata(f).ok()).map(|m| (m.mtime(), m.mtime_nsec()));
            out.push(((begun, since), (b, i)));
        }
    }
    out.sort_by_key(|&(order, _)| order);
    out.into_iter().map(|(_, at)| at).collect()
}

/// The job (BgKind::ReadInk, in the background child): the pages of notebook `id`, or of every notebook when it is
/// empty, whose text is missing or not current, read with the recognizer installed. 0 when done (or there is no
/// recognizer), CODE_MORE when its time ran out with pages left, -1 when the recognizer does not load or a page's
/// text could not be kept.
pub fn bg_read_ink(id: &str, dpi: f32) -> i32 {
    let _ = dpi; // (the pages' erased ink is checked at store_dpi(), as compaction checks it)
    read_ink(id, READ_SLICE_MS)
}

fn read_ink(id: &str, slice: u32) -> i32 {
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
    let until = real_now_ms() + slice as u64;
    let mut all = Vec::new();
    if id.is_empty() {
        store_list(&mut all);
    } else {
        let mut nb = NotebookInfo::default();
        if store_load_info(id, &mut nb) == 0 {
            all.push(nb);
        }
    }
    let mut books: Vec<Book> = all.into_iter().filter_map(Book::new).collect();
    books.iter().for_each(Book::sweep);
    let mut read = 0;
    for (b, i) in unread(&books, &stamp) {
        let book = &books[b];
        if book.shut {
            continue;
        }
        // (only a run that has read a page is queued again: with nowhere to keep a text, each would find the same
        // pages unread, and there would be no last one)
        if read > 0 && real_now_ms() >= until {
            qlog!("hwr: %d page(s) read, more left", read);
            return CODE_MORE;
        }
        let pid = book.nb.page_ids[i];
        let Some(page) = settled_page_stamp(&book.page(pid)) else { continue };
        let mut p: Option<Box<Page>> = None;
        if store_read_page(&book.nb, i as i32, &mut p) != 0 {
            continue;
        }
        let Some(p) = p else { continue };
        // (a page whose file cannot be read now comes back blank, store_read_page: it is left as it is for another
        // run, not kept as a page with nothing on it)
        if p.strokes.is_empty() && !page_reads(&book.page(pid)) {
            qlog!("hwr: %s: a page does not read now, left for another run", book.nb.id.as_str());
            continue;
        }
        // (that its reading began is written first, with the lines it had, which Find goes on finding: a page that
        // ends this child has said so, and an index that takes no file says so before the page is read for nothing)
        let had = book.text(pid).map_or(Vec::new(), |t| t.2);
        // (erased ink at the dpi the strokes were read at, as compaction checks it: bgwork_compact.rs)
        let kept = book.keep(pid, page, &format!("{stamp}{BEGUN}"), &had)
            && book.keep(pid, page, &stamp, &read_page_text(&r, &reader, &p, store_dpi()));
        if kept {
            read += 1;
        } else {
            books[b].shut = true;
        }
    }
    let shut = books.iter().filter(|b| b.shut).count() as i32;
    if read > 0 {
        qlog!("hwr: %d page(s) read", read);
    }
    if shut > 0 {
        qlog!("hwr: %d notebook(s) could not keep their pages' text: left for another run", shut);
        return -1;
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

/// The lines read on one page, each with its box; none for a page not read yet.
pub fn ink_text_page(nb: &NotebookInfo, pid: u32) -> Vec<TextLine> {
    let mut dir = String::new();
    if store_notebook_dir(nb.id.as_str(), &mut dir, 600) != 0 {
        return Vec::new();
    }
    let data = read_file_max(&format!("{dir}/{INK_INDEX_DIR}/p{pid}.txt"), TEXT_FILE_MAX);
    data.and_then(|d| page_text_parse(&d)).map_or_else(Vec::new, |t| t.2)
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
    use crate::hwrpage::writing_ink;
    use crate::filestamp::tests_clock::Clock;

    #[test]
    fn a_page_text_reads_back_as_written() {
        let lines = vec![
            TextLine { bbox: [10, 20, 300, 60], text: "Buy milk".into() },
            TextLine { bbox: [12, 80, 410, 130], text: "call the\tdentist".into() },
        ];
        let data = page_text_serialize(0x1b2c3d4e5f6071, "org.example.hwr 1.0.0 abcd 1", &lines);
        let (page, reader, back) = page_text_parse(&data).expect("reads");
        assert_eq!((page.as_str(), reader.as_str()), ("001b2c3d4e5f6071", "org.example.hwr 1.0.0 abcd 1"));
        assert!(is_of(&page, 0x1b2c3d4e5f6071) && !is_of(&page, 0x1b2c3d4e5f6073));
        assert!(!is_of("001b2c3d4e5f6070", 0x1b2c3d4e5f6070), "a page read before it had settled");
        assert!(!is_of("4096:12288:1700000000:120000000", 0x1b2c3d4e5f6071), "a text of before 2.5");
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

    /// A data root of the test's own.
    fn store(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("grimoire-hwrindex-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(store_init(root.to_str().unwrap()), 0);
        root
    }

    /// The fixture's tiny model, as a recognizer installed.
    fn install_tiny() {
        install(include_bytes!("../../tools/hwr/fixtures/tiny/model.bin"));
    }
    fn install(tiny: &[u8]) {
        let m = format!(
            "name: Tiny\nid: org.example.tiny\nversion: 1.0.0\ntype: recognizer\nauthor: Grimoire\nplatforms: [all]\n\
             artifact:\n  path: model.bin\n  sha256: {}\n  size: {}\n",
            crate::sha256::sha256_of(tiny),
            tiny.len()
        );
        crate::hwrpkg::recognizer_package_install(&m, tiny, "").unwrap();
    }

    /// A notebook of `pages` written pages, and its index's folder.
    fn book(name: &str, pages: usize) -> (NotebookInfo, String) {
        let mut nb = NotebookInfo::default();
        assert_eq!(store_create(name, "", PaperKind::default(), &mut nb), 0);
        for i in 1..pages {
            assert_eq!(store_add_page(&mut nb, i as i32, PaperKind::default()), 0);
        }
        for i in 0..pages {
            assert_eq!(store_save_page(&nb, i as i32, &two_lines()), 0);
        }
        let mut dir = String::new();
        store_notebook_dir(nb.id.as_str(), &mut dir, 600);
        (nb, format!("{dir}/{INK_INDEX_DIR}"))
    }

    /// Puts a notebook after the others in the Library's list (the last changed is first, and these are all of one
    /// second).
    fn long_ago(index: &str) {
        let ini = index.replace(INK_INDEX_DIR, "notebook.ini");
        let t = std::fs::read_to_string(&ini).unwrap();
        let t: Vec<&str> = t.lines().map(|l| if l.starts_with("modified=") { "modified=1000" } else { l }).collect();
        std::fs::write(&ini, t.join("\n") + "\n").unwrap();
    }

    /// One run of the job over every notebook, its time up as soon as it has read a page: a page a slice, as a full
    /// page of writing is on the Kindle.
    fn slice() -> i32 {
        read_ink("", 0)
    }

    /// Which of a notebook's pages have a text that a reading ended with, by their place in it.
    fn read_pages_of(nb: &NotebookInfo, index: &str) -> Vec<usize> {
        let ended = |pid: &u32| {
            read_file_max(&format!("{index}/p{pid}.txt"), TEXT_FILE_MAX)
                .and_then(|d| page_text_parse(&d))
                .is_some_and(|(_, reader, _)| reader.ends_with(&format!(" {READING}")))
        };
        (0..nb.page_ids.len()).filter(|&i| ended(&nb.page_ids[i])).collect()
    }

    // A full storage, or an index that takes no file: a run queued again for pages it cannot keep the text of
    // would read the same ones for as long as Grimoire runs.
    #[test]
    fn a_run_that_keeps_nothing_is_not_queued_again() {
        let root = store("shut");
        let _settled = Clock::later(5); // (nothing here waits for a page to settle)
        install_tiny();
        let (good, good_index) = book("Good", 2);
        long_ago(&good_index);
        let (shut, index) = book("Shut", 3);
        // (a folder at a text's name takes no file, whoever runs the test)
        for pid in &shut.page_ids {
            std::fs::create_dir_all(format!("{index}/p{pid}.txt/x")).unwrap();
        }
        let runs: Vec<i32> = (0..4).map(|_| slice()).collect();
        assert_eq!(read_pages_of(&good, &good_index), [0, 1], "the notebooks beside it are read: {runs:?}");
        assert!(read_pages_of(&shut, &index).is_empty());
        assert_ne!(runs[3], CODE_MORE, "and then there is no more to do: {runs:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    // The page under the pen is saved every few seconds, and its notebook is the first of the list: read again at
    // every slice, it left the others none.
    #[test]
    fn a_page_written_on_does_not_hold_the_others_back() {
        let root = store("open");
        let _settled = Clock::later(5); // (nothing here waits for a page to settle)
        install_tiny();
        let (other, other_index) = book("Other", 4);
        long_ago(&other_index);
        let (mut open, open_index) = book("Open", 1);
        let mut p = two_lines();
        let mut done = Vec::new();
        for _ in 0..8 {
            let rc = slice();
            done.push(read_pages_of(&other, &other_index).len());
            if rc != CODE_MORE {
                break;
            }
            let last = p.strokes.last().unwrap().clone();
            p.strokes.push(last);
            assert_eq!(store_save_page(&open, 0, &p), 0);
            assert_eq!(store_save_info(&mut open), 0);
        }
        assert_eq!(done, [0, 1, 2, 3, 4, 4], "a page of the other notebook at each slice after the open page's first");
        assert_eq!(read_pages_of(&open, &open_index), [0]);
        assert_eq!(slice(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    // What a lasso took is read as its page is for Find, line by line, each with the strokes it was read from; ink that was
    // not taken is neither read nor named.
    #[test]
    fn a_selection_is_read_as_its_page_is() {
        let root = store("selection");
        let _settled = Clock::later(5);
        let (nb, _) = book("Pages", 1);
        // (as large as the screen has it, which is how the index reads it)
        let mut p = None;
        assert_eq!(store_load_page(&nb, 0, 1860, 2480, &mut p), 0);
        let p = p.unwrap();
        let n = p.strokes.len();
        assert!(crate::hwrselect::ink_read_here(&p, vec![true; n]).is_none(), "no recognizer");
        install(&sure_model(20.0));
        while slice() == CODE_MORE {}
        let page: Vec<(String, [i32; 4])> = ink_text_page(&nb, nb.page_ids[0]).into_iter().map(|l| (l.text, l.bbox)).collect();
        assert_eq!(page.len(), 2);
        let all = crate::hwrselect::ink_read_here(&p, vec![true; n]).unwrap();
        assert_eq!(all.iter().map(|l| (l.text.clone(), l.bbox)).collect::<Vec<_>>(), page);
        // the second line alone: its strokes by their places on the page
        let second = crate::hwrselect::ink_read_here(&p, (0..n).map(|i| i >= 3).collect()).unwrap();
        assert!(second.len() == 1 && second.iter().all(|l| l.strokes == [3, 4, 5] && l.bbox[1] > 600 && (l.foot - 702).abs() < 80), "{second:?}");
        assert_eq!(crate::hwrselect::ink_read_here(&p, vec![false; n]).unwrap(), []);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A run that ends over the first page it reads, as a child the kernel kills does: nothing after it is run.
    fn killed() {
        ENDS_IN_PAGE.with(|c| c.set(true));
        let run = std::panic::catch_unwind(slice);
        ENDS_IN_PAGE.with(|c| c.set(false));
        assert!(run.is_err(), "the run was to end inside a page");
        std::thread::sleep(std::time::Duration::from_millis(20)); // (some systems' file times move in steps)
    }

    // A child killed over a page leaves nothing but what it wrote before: the next run begins with the others.
    #[test]
    fn a_page_that_ended_its_reader_comes_last() {
        let root = store("ended");
        let _settled = Clock::later(5); // (nothing here waits for a page to settle)
        install_tiny();
        let (nb, index) = book("Pages", 3);
        // (what the page had is found until it is read)
        let line = TextLine { bbox: [100, 270, 720, 330], text: "Call the Dentist".into() };
        std::fs::create_dir(&index).unwrap();
        std::fs::write(format!("{index}/p{}.txt", nb.page_ids[0]), page_text_serialize(5, "before", &[line])).unwrap();
        killed();
        assert!(read_pages_of(&nb, &index).is_empty());
        assert_eq!(ink_text_search(&nb, "dentist", 5).len(), 1);
        let after: Vec<Vec<usize>> = (0..3)
            .map(|_| {
                slice();
                read_pages_of(&nb, &index)
            })
            .collect();
        assert_eq!(after, [vec![1], vec![1, 2], vec![0, 1, 2]]);
        let _ = std::fs::remove_dir_all(&root);
    }

    // Two of them take turns, so one that ends every reader does not keep the other from being read.
    #[test]
    fn pages_that_ended_their_readers_take_turns() {
        let root = store("turns");
        let _settled = Clock::later(5); // (nothing here waits for a page to settle)
        install_tiny();
        let (nb, index) = book("Pages", 2);
        killed(); // (over the first)
        killed(); // (over the second, the first being last by now)
        killed(); // (over the first again)
        slice();
        assert_eq!(read_pages_of(&nb, &index), [1]);
        slice();
        assert_eq!(read_pages_of(&nb, &index), [0, 1]);
        let _ = std::fs::remove_dir_all(&root);
    }

    // A page whose file gives nothing now is not kept as a page with no writing: it is read once it reads.
    #[test]
    fn a_page_that_does_not_read_now_is_read_later() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: geteuid has no preconditions. (root reads any file: nothing to see there)
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let root = store("later");
        let _settled = Clock::later(5); // (nothing here waits for a page to settle)
        install_tiny();
        let (nb, index) = book("Later", 3);
        let page = index.replace(INK_INDEX_DIR, &format!("p{}.qpg", nb.page_ids[1]));
        std::fs::set_permissions(&page, std::fs::Permissions::from_mode(0)).unwrap();
        assert_eq!(read_ink("", 600_000), 0);
        assert_eq!(read_pages_of(&nb, &index), [0, 2]);
        std::fs::set_permissions(&page, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(read_ink("", 600_000), 0);
        assert_eq!(read_pages_of(&nb, &index), [0, 1, 2]);
        let _ = std::fs::remove_dir_all(&root);
    }

    // The job runs as a notebook is left, its last page saved a moment ago. That page is given the time to settle, so
    // the text it is read into holds: the next run has nothing to read.
    #[test]
    fn a_page_just_saved_settles_and_is_read_once() {
        let root = store("settles");
        install_tiny();
        let (nb, index) = book("Pages", 2);
        let texts = || nb.page_ids.iter().map(|pid| std::fs::metadata(format!("{index}/p{pid}.txt")).unwrap().modified().unwrap()).collect::<Vec<_>>();
        assert_eq!(read_ink("", 600_000), 0);
        assert_eq!(read_pages_of(&nb, &index), [0, 1]);
        let read = texts();
        assert_eq!(read_ink("", 600_000), 0);
        assert_eq!(texts(), read, "no page is read twice");
        // A page written over at the same size, in the same step of the storage's clock as far as its times say: its
        // text was read when no other write could share them, so the page has another time and is read again.
        assert_eq!(store_save_page(&nb, 1, &two_lines()), 0);
        assert_eq!(read_ink("", 600_000), 0);
        assert!(texts()[0] == read[0] && texts()[1] != read[1]);
        let _ = std::fs::remove_dir_all(&root);
    }

    // An index that is a link to another folder is none of Grimoire's: nothing behind it is written or taken away.
    #[test]
    fn a_linked_index_is_left_alone() {
        let root = store("link");
        let _settled = Clock::later(5); // (nothing here waits for a page to settle)
        install_tiny();
        let (nb, index) = book("Link", 1);
        let outside = root.join("outside");
        std::fs::create_dir(&outside).unwrap();
        let (own, other) = (outside.join(format!("p{}.txt", nb.page_ids[0])), outside.join("p777.txt"));
        std::fs::write(&own, b"mine").unwrap();
        std::fs::write(&other, b"mine").unwrap();
        std::os::unix::fs::symlink(&outside, &index).unwrap();
        assert_ne!(slice(), CODE_MORE);
        assert_eq!(std::fs::read(&own).unwrap(), b"mine", "not written over");
        assert_eq!(std::fs::read(&other).unwrap(), b"mine", "not swept");
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 2, "and nothing put beside them");
        assert!(std::fs::symlink_metadata(&index).unwrap().is_symlink());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_job_reads_what_changed_and_find_reads_it_back() {
        let root = store("reads");
        let _settled = Clock::later(5); // (nothing here waits for a page to settle)
        let mut nb = NotebookInfo::default();
        assert_eq!(store_create("Test", "", PaperKind::default(), &mut nb), 0);
        assert_eq!(store_save_page(&nb, 0, &two_lines()), 0);
        assert_eq!(bg_read_ink("", 300.0), 0, "no recognizer: nothing to do");
        let mut dir = String::new();
        store_notebook_dir(nb.id.as_str(), &mut dir, 600);
        let text = format!("{dir}/{INK_INDEX_DIR}/p{}.txt", nb.page_ids[0]);
        assert!(std::fs::metadata(&text).is_err());

        install_tiny();
        assert_eq!(bg_read_ink("", 300.0), 0);
        let first = std::fs::read(&text).expect("the page's text is written");
        let (page, reader, _) = page_text_parse(&first).unwrap();
        assert!(reader.starts_with("org.example.tiny 1.0.0 "));
        assert!(reader.ends_with(&format!(" {} {READING}", crate::hwr::SPEC_VERSION)));
        assert!(is_of(&page, page_stamp(&format!("{dir}/p{}.qpg", nb.page_ids[0])).unwrap()));
        let before = std::fs::metadata(&text).unwrap().modified().unwrap();
        assert_eq!(bg_read_ink(nb.id.as_str(), 300.0), 0);
        assert_eq!(std::fs::metadata(&text).unwrap().modified().unwrap(), before, "a current page is not read again");

        // a text Find reads (the tiny model's reading is nonsense; one written by hand stands for a real one)
        let line = TextLine { bbox: [100, 270, 720, 330], text: "Call the Dentist".into() };
        let stamp = page_stamp(&format!("{dir}/p{}.qpg", nb.page_ids[0])).unwrap();
        write_file_atomic(&text, &page_text_serialize(stamp, &reader, &[line.clone()]));
        assert_eq!(ink_text_search(&nb, "the dentist", 5), vec![TextHit { page: 0, line: line.clone() }]);
        assert!(ink_text_search(&nb, "doctor", 5).is_empty());
        assert_eq!(ink_text_lines(&nb).len(), 1);

        // a page read before the drawings were left out (a stamp with no READING) is read again, once
        let old = reader.strip_suffix(&format!(" {READING}")).unwrap();
        write_file_atomic(&text, &page_text_serialize(stamp, old, &[line.clone()]));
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
    fn sure_model(more: f32) -> Vec<u8> {
        let mut blob = include_bytes!("../../tools/hwr/fixtures/tiny/model.bin").to_vec();
        let symbol = 1 + (b'a' - b' ') as usize;
        // (the outputs' biases are the last weights, with the word list after them)
        let at = blob.len() - "the\nand\nof\n".len() - 4 * (96 - symbol);
        let b = f32::from_le_bytes(blob[at..at + 4].try_into().unwrap());
        blob[at..at + 4].copy_from_slice(&(b + more).to_le_bytes());
        blob
    }
    fn sure_of_a(more: f32) -> Recognizer {
        let blob = sure_model(more);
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

    // Ink that was erased stays in the page's file until compaction: it is not read.
    #[test]
    fn an_erased_line_is_not_read() {
        let r = sure_of_a(20.0);
        let reader = Reader::new(None, &r.model.alphabet).unwrap();
        let made = |tool: ToolKind, seed: u32, pts: &[PenSample]| {
            let mut prm = ToolParams::default();
            tool_params_default(tool, &mut prm);
            let mut s = stroke_new(tool, &prm, seed);
            pts.iter().for_each(|q| stroke_append(&mut s, q, 300.0));
            s
        };
        let mut p = page_new(1404, 1872, PaperKind::default());
        for (k, s) in two_lines().strokes.iter().enumerate() {
            page_add(&mut p, made(TOOL_BALLPOINT, k as u32 + 1, &s.pts));
        }
        let both = read_page_text(&r, &reader, &p, 300.0);
        assert_eq!(both.len(), 2);
        // (the first line's writing goes from y 270 to 330)
        for k in 0..10 {
            let y = 255.0 + k as f32 * 10.0;
            let across: Vec<PenSample> = (0..90).map(|i| PenSample { x: 80.0 + i as f32 * 10.0, y, pressure: 1.0, t_ms: 9000 + i, ..Default::default() }).collect();
            page_add(&mut p, made(TOOL_ERASER, erase_seed(TOOL_ERASER, 100 + k), &across));
        }
        assert_eq!(read_page_text(&r, &reader, &p, 300.0), both[1..], "the other line, as it was");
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
