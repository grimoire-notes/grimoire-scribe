//! The Kindle notebook import's memory (issue #467): a large notebook imports holding about one copy of its
//! file, not several. A notebook is made here as the Scribe writes one (rust/src/nbk.rs reads it: a SQLite
//! database of Ion fragments, in Amazon's fingerprint wrapping), imported as the import child does it, and every
//! byte the import asks of the allocator is counted. The counting allocator is this test binary's own, so the
//! numbers are exact and the same on any system; its own binary, so nothing else a test did weighs on them.
//!
//! And what the reading costs when the file is not as the Scribe writes it: small notebooks made here, each
//! changed where one of the reader's guards looks, are refused at once.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grew(n: usize) {
    let now = LIVE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(now, Relaxed);
}

// SAFETY: every call goes to the system allocator as it came; the counters are only added to and read.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            grew(l.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            grew(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        LIVE.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, n) };
        if !q.is_null() {
            // (counted as a block that moves: the new one is there before the old one goes)
            grew(n);
            LIVE.fetch_sub(l.size(), Relaxed);
        }
        q
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// One test at a time: the counters are the whole process's.
static ONE: Mutex<()> = Mutex::new(());

/// The most the import may hold at once, as a multiple of the file's size: the file once (its fingerprint
/// records taken out in place), the index of its fragments, and one page (its fragments read, its ink, the page
/// written). A second whole copy of the file, or every page's ink at once, goes over it. Measured (2026-12-10) on
/// the notebook made below: 1.59 times its size, 8.43 before issue #467; on a real notebook of 98 MB and 185 pages,
/// 1.28 times, 5.63 before.
const MAX_TIMES_FILE: f64 = 2.0;

/// The bytes asked of the allocator and not given back, at their peak while f runs, over what was held before.
fn peak_of<R>(f: impl FnOnce() -> R) -> (R, usize) {
    let base = LIVE.load(Relaxed);
    PEAK.store(base, Relaxed);
    let r = f();
    (r, PEAK.load(Relaxed) - base)
}

// ---- a notebook as the Scribe writes one ----

/// Amazon Ion's binary values, as nbk.rs reads them.
mod ion {
    /// Ion's VarUInt: seven bits a byte, the last byte's high bit set.
    pub fn var_uint(out: &mut Vec<u8>, v: u64) {
        let mut groups = Vec::new();
        let mut v = v;
        loop {
            groups.push((v & 0x7F) as u8);
            v >>= 7;
            if v == 0 {
                break;
            }
        }
        groups[0] |= 0x80;
        out.extend(groups.iter().rev());
    }

    fn typed(t: u8, body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(body.len() + 6);
        if body.len() < 14 {
            out.push(t << 4 | body.len() as u8);
        } else {
            out.push(t << 4 | 14);
            var_uint(&mut out, body.len() as u64);
        }
        out.extend_from_slice(body);
        out
    }

    fn magnitude(v: u64) -> Vec<u8> {
        let b = v.to_be_bytes();
        b[b.iter().take_while(|&&x| x == 0).count()..].to_vec()
    }

    pub fn int(v: u64) -> Vec<u8> {
        typed(2, &magnitude(v))
    }
    pub fn float(v: f64) -> Vec<u8> {
        typed(4, &v.to_be_bytes())
    }
    pub fn symbol(id: u32) -> Vec<u8> {
        typed(7, &magnitude(id as u64))
    }
    pub fn string(s: &str) -> Vec<u8> {
        typed(8, s.as_bytes())
    }
    pub fn blob(b: &[u8]) -> Vec<u8> {
        typed(10, b)
    }
    pub fn list(items: &[Vec<u8>]) -> Vec<u8> {
        typed(11, &items.concat())
    }
    pub fn structure(fields: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, v) in fields {
            var_uint(&mut body, *id as u64);
            body.extend_from_slice(v);
        }
        typed(13, &body)
    }
    /// A fragment's blob: the version marker, then its value annotated with its type.
    pub fn fragment(ftype: u32, value: &[u8]) -> Vec<u8> {
        let mut anns = Vec::new();
        var_uint(&mut anns, ftype as u64);
        let mut body = Vec::new();
        var_uint(&mut body, anns.len() as u64);
        body.extend(anns);
        body.extend_from_slice(value);
        let mut out = vec![0xE0, 0x01, 0x00, 0xEA];
        out.extend(typed(14, &body));
        out
    }
}

/// A SQLite database of 4 KiB pages: table B-trees with their overflow pages, and the schema on page 1.
mod sqlite {
    pub const PAGE: usize = 4096;

    /// SQLite's varint (below 2^56 here): seven bits a byte, the high bit set on all but the last.
    pub fn varint(out: &mut Vec<u8>, v: u64) {
        assert!(v < 1 << 56);
        let mut groups = Vec::new();
        let mut v = v;
        loop {
            groups.push((v & 0x7F) as u8);
            v >>= 7;
            if v == 0 {
                break;
            }
        }
        for (i, g) in groups.iter().rev().enumerate() {
            out.push(if i + 1 < groups.len() { g | 0x80 } else { *g });
        }
    }

    pub enum Col<'a> {
        Text(&'a str),
        Blob(&'a [u8]),
        Int(i64),
    }

    pub fn record(cols: &[Col]) -> Vec<u8> {
        let mut types = Vec::new();
        let mut body = Vec::new();
        for c in cols {
            match c {
                Col::Text(s) => {
                    varint(&mut types, 13 + 2 * s.len() as u64);
                    body.extend_from_slice(s.as_bytes());
                }
                Col::Blob(b) => {
                    varint(&mut types, 12 + 2 * b.len() as u64);
                    body.extend_from_slice(b);
                }
                Col::Int(0) => types.push(8),
                Col::Int(1) => types.push(9),
                Col::Int(v) => {
                    types.push(4);
                    body.extend_from_slice(&(*v as i32).to_be_bytes());
                }
            }
        }
        // (the header's length counts its own varint)
        let mut len = types.len() + 1;
        if len >= 128 {
            len += 1;
        }
        let mut out = Vec::new();
        varint(&mut out, len as u64);
        out.extend(types);
        out.extend(body);
        out
    }

    pub struct Db {
        pages: Vec<Vec<u8>>,
        schema: Vec<Vec<u8>>,
    }

    impl Db {
        pub fn new() -> Db {
            Db { pages: vec![vec![0; PAGE]], schema: Vec::new() }
        }

        fn alloc(&mut self) -> u32 {
            self.pages.push(vec![0; PAGE]);
            self.pages.len() as u32
        }

        fn leaf(&mut self, cells: &[Vec<u8>]) -> u32 {
            let n = self.alloc();
            let pg = &mut self.pages[n as usize - 1];
            write_cells(pg, 0, 0x0D, cells);
            n
        }

        /// An interior page over `children` (page, last rowid): the last is its right-most child.
        fn interior(&mut self, children: &[(u32, u64)]) -> (u32, u64) {
            let (last, key) = *children.last().unwrap();
            let cells: Vec<Vec<u8>> = children[..children.len() - 1]
                .iter()
                .map(|&(child, key)| {
                    let mut c = child.to_be_bytes().to_vec();
                    varint(&mut c, key);
                    c
                })
                .collect();
            let n = self.alloc();
            let pg = &mut self.pages[n as usize - 1];
            write_cells(pg, 0, 0x05, &cells);
            pg[8..12].copy_from_slice(&last.to_be_bytes());
            (n, key)
        }

        /// A table of these rows (rowids 1, 2, ...), listed in the schema; its root page.
        pub fn table(&mut self, name: &str, sql: &str, rows: &[Vec<u8>]) -> u32 {
            let usable = PAGE;
            let max_local = usable - 35;
            let min_local = (usable - 12) * 32 / 255 - 23;
            let mut leaves: Vec<(u32, u64)> = Vec::new();
            let mut cells: Vec<Vec<u8>> = Vec::new();
            let mut used = 8;
            for (i, p) in rows.iter().enumerate() {
                let rowid = i as u64 + 1;
                let mut cell = Vec::new();
                varint(&mut cell, p.len() as u64);
                varint(&mut cell, rowid);
                if p.len() <= max_local {
                    cell.extend_from_slice(p);
                } else {
                    let k = min_local + (p.len() - min_local) % (usable - 4);
                    let local = if k <= max_local { k } else { min_local };
                    cell.extend_from_slice(&p[..local]);
                    // the rest on overflow pages: each the next one's number (0 on the last), then usable-4 bytes
                    let chunks: Vec<&[u8]> = p[local..].chunks(usable - 4).collect();
                    let first = self.pages.len() as u32 + 1;
                    for (j, ch) in chunks.iter().enumerate() {
                        let n = self.alloc();
                        let next = if j + 1 < chunks.len() { n + 1 } else { 0 };
                        let pg = &mut self.pages[n as usize - 1];
                        pg[..4].copy_from_slice(&next.to_be_bytes());
                        pg[4..4 + ch.len()].copy_from_slice(ch);
                    }
                    cell.extend_from_slice(&first.to_be_bytes());
                }
                if used + 2 + cell.len() > usable && !cells.is_empty() {
                    let n = self.leaf(&cells);
                    leaves.push((n, rowid - 1));
                    cells.clear();
                    used = 8;
                }
                used += 2 + cell.len();
                cells.push(cell);
            }
            let n = self.leaf(&cells);
            leaves.push((n, rows.len() as u64));
            let mut level = leaves;
            while level.len() > 1 {
                let mut up = Vec::new();
                let mut group: Vec<(u32, u64)> = Vec::new();
                let mut used = 12;
                for &(child, key) in &level {
                    let size = 2 + 4 + 9;
                    if used + size > usable {
                        up.push(self.interior(&group));
                        group.clear();
                        used = 12;
                    }
                    used += size;
                    group.push((child, key));
                }
                up.push(self.interior(&group));
                level = up;
            }
            let root = level[0].0;
            self.schema.push(record(&[Col::Text("table"), Col::Text(name), Col::Text(name), Col::Int(root as i64), Col::Text(sql)]));
            root
        }

        /// The file: page 1 (the header and the schema) and the rest.
        pub fn bytes(mut self) -> Vec<u8> {
            let npages = self.pages.len() as u32;
            let schema = std::mem::take(&mut self.schema);
            let cells: Vec<Vec<u8>> = schema
                .iter()
                .enumerate()
                .map(|(i, rec)| {
                    let mut c = Vec::new();
                    varint(&mut c, rec.len() as u64);
                    varint(&mut c, i as u64 + 1);
                    c.extend_from_slice(rec);
                    c
                })
                .collect();
            let p1 = &mut self.pages[0];
            p1[..16].copy_from_slice(b"SQLite format 3\0");
            p1[16..18].copy_from_slice(&(PAGE as u16).to_be_bytes());
            p1[18] = 1;
            p1[19] = 1;
            p1[21] = 64;
            p1[22] = 32;
            p1[23] = 32;
            p1[24..28].copy_from_slice(&1u32.to_be_bytes()); // change counter
            p1[28..32].copy_from_slice(&npages.to_be_bytes());
            p1[40..44].copy_from_slice(&1u32.to_be_bytes()); // schema cookie
            p1[44..48].copy_from_slice(&4u32.to_be_bytes()); // schema format
            p1[56..60].copy_from_slice(&1u32.to_be_bytes()); // UTF-8
            p1[92..96].copy_from_slice(&1u32.to_be_bytes()); // valid for change 1
            p1[96..100].copy_from_slice(&3_045_001u32.to_be_bytes());
            write_cells(p1, 100, 0x0D, &cells);
            self.pages.concat()
        }
    }

    /// A B-tree page's header at `hdr`, its cell pointers after it and its cells at the page's end.
    fn write_cells(pg: &mut [u8], hdr: usize, kind: u8, cells: &[Vec<u8>]) {
        pg[hdr] = kind;
        pg[hdr + 3..hdr + 5].copy_from_slice(&(cells.len() as u16).to_be_bytes());
        let ptrs = hdr + if kind == 0x05 { 12 } else { 8 };
        let mut top = PAGE;
        for (i, c) in cells.iter().enumerate() {
            top -= c.len();
            pg[top..top + c.len()].copy_from_slice(c);
            pg[ptrs + 2 * i..ptrs + 2 * i + 2].copy_from_slice(&(top as u16).to_be_bytes());
        }
        assert!(ptrs + 2 * cells.len() <= top, "the cells fit their page");
        pg[hdr + 5..hdr + 7].copy_from_slice(&(top as u16).to_be_bytes());
    }
}

/// Amazon's fingerprint records: one at 1 KiB, then one before every 1 MiB of the database.
fn fingerprint(db: &[u8]) -> Vec<u8> {
    let mut out = db[..1024].to_vec();
    for chunk in db[1024..].chunks(1 << 20) {
        let mut rec = vec![0u8; 1024];
        rec[..4].copy_from_slice(&[0xFA, 0x50, 0x0A, 0x5F]);
        out.extend(rec);
        out.extend_from_slice(chunk);
    }
    out
}

/// Amazon's delta-of-delta point array (nbk.rs decode_values) for these values.
fn point_array(values: &[i64]) -> Vec<u8> {
    let mut nibbles = Vec::with_capacity(values.len());
    let mut operands = Vec::new();
    let (mut prev, mut change) = (0i64, 0i64);
    for (i, &v) in values.iter().enumerate() {
        let inc = if i == 0 {
            v
        } else {
            let d = v - prev;
            let inc = d - change;
            change = d;
            inc
        };
        prev = v;
        let m = inc.unsigned_abs();
        let mut nib = if m <= 3 {
            4 | m as u8
        } else if m < 1 << 8 {
            operands.push(m as u8);
            1
        } else if m < 1 << 16 {
            operands.extend_from_slice(&(m as u16).to_le_bytes());
            2
        } else {
            assert!(m < 1 << 24);
            operands.extend_from_slice(&(m as u32).to_le_bytes()[..3]);
            3
        };
        if inc < 0 {
            nib |= 8;
        }
        nibbles.push(nib);
    }
    let mut out = vec![1, 1];
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    for pair in nibbles.chunks(2) {
        out.push(pair[0] << 4 | pair.get(1).copied().unwrap_or(0));
    }
    out.extend(operands);
    out
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> i64 {
        (self.next() % n) as i64
    }
    /// A step of a hand's path: mostly a byte's worth, sometimes nothing to speak of, now and then a jump.
    fn step(&mut self) -> i64 {
        match self.below(10) {
            0 | 1 => self.below(7) - 3,
            9 => self.below(2000) - 1000,
            _ => self.below(400) - 200,
        }
    }
}

/// What a page must read as, hashed (FNV-1a) the same way for what was written and what was read.
struct Digest(u64);
impl Digest {
    fn new() -> Digest {
        Digest(14695981039346656037)
    }
    fn add(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ x as u64).wrapping_mul(1099511628211);
        }
    }
    fn page(&mut self, w: f64, h: f64, strokes: usize) {
        self.add(&w.to_bits().to_le_bytes());
        self.add(&h.to_bits().to_le_bytes());
        self.add(&(strokes as u64).to_le_bytes());
    }
    fn stroke(&mut self, s: &grimoire::nbk::NbkStroke) {
        self.add(&s.thickness.to_bits().to_le_bytes());
        self.add(&s.brush.to_le_bytes());
        self.add(&(s.points.len() as u64).to_le_bytes());
        for &(x, y) in &s.points {
            self.add(&x.to_bits().to_le_bytes());
            self.add(&y.to_bits().to_le_bytes());
        }
        self.add(&(s.pressure.len() as u64).to_le_bytes());
        for p in &s.pressure {
            self.add(&p.to_bits().to_le_bytes());
        }
    }
}

fn digest_of(nb: &grimoire::nbk::NbkNotebook) -> u64 {
    let mut d = Digest::new();
    for p in &nb.pages {
        d.page(p.canvas_w, p.canvas_h, p.strokes.len());
        for s in &p.strokes {
            d.stroke(s);
        }
    }
    d.0
}

fn strokes_of(rng: &mut Rng, n: usize) -> (Vec<Vec<u8>>, Vec<grimoire::nbk::NbkStroke>) {
    (0..n).map(|_| stroke(rng)).unzip()
}

/// What the notebook made must read as.
struct Expect {
    pages: usize,
    strokes_by_page: Vec<usize>,
    points: usize,
    digest: u64,
}

/// How big a notebook to make.
struct Plan {
    pages: usize,
    stories_per_page: usize,
    strokes_per_story: usize,
}

// symbols: Ion's own, YJ_symbols' as `$<id>` up to 860, and the notebook's from 861 on
const S_NAME: u32 = 4;
const S_VERSION: u32 = 5;
const S_IMPORTS: u32 = 6;
const S_SYMBOLS: u32 = 7;
const S_MAX_ID: u32 = 8;
const S_SYMTAB: u32 = 3;
const LOCAL: [&str; 12] = [
    "nmdl.canvas_width",
    "nmdl.canvas_height",
    "nmdl.type",
    "nmdl.stroke",
    "nmdl.thickness",
    "nmdl.brush_type",
    "nmdl.stroke_bounds",
    "nmdl.stroke_points",
    "nmdl.num_points",
    "nmdl.position_x",
    "nmdl.position_y",
    "nmdl.pressure",
];
fn local(name: &str) -> u32 {
    861 + LOCAL.iter().position(|n| *n == name).unwrap() as u32
}

/// A hand's path along one axis: n positions, each step's change of speed from Rng::step.
fn path(rng: &mut Rng, n: usize) -> Vec<i64> {
    let (mut v, mut d) = (rng.below(2000), rng.below(60) - 30);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(v);
        d = (d + rng.step()).clamp(-3000, 3000);
        v += d;
    }
    out
}

/// One stroke: its fragment value, and what nbk.rs reads of it.
fn stroke(rng: &mut Rng) -> (Vec<u8>, grimoire::nbk::NbkStroke) {
    let n = 120 + rng.below(160) as usize;
    let (bx, by) = (rng.below(12000), rng.below(18000));
    let xs = path(rng, n);
    let ys = path(rng, n);
    let mut p = 1500 + rng.below(1500);
    let pressure: Vec<i64> = (0..n)
        .map(|_| {
            p = (p + rng.below(41) - 20).clamp(0, 4095);
            p
        })
        .collect();
    let brush = [0, 1, 5, 6, 7, 9][rng.below(6) as usize];
    // (a thickness is an int or a float in the Scribe's files)
    let (thick_ion, thickness) = if rng.below(2) == 0 { (ion::int(24), 24.0) } else { (ion::float(23.625), 23.625) };
    let value = ion::structure(&[
        (local("nmdl.type"), ion::symbol(local("nmdl.stroke"))),
        (local("nmdl.thickness"), thick_ion),
        (local("nmdl.brush_type"), ion::int(brush as u64)),
        (local("nmdl.stroke_bounds"), ion::list(&[ion::int(bx as u64), ion::int(by as u64), ion::int(4000), ion::int(4000)])),
        (
            local("nmdl.stroke_points"),
            ion::structure(&[
                (local("nmdl.num_points"), ion::int(n as u64)),
                (local("nmdl.position_x"), ion::blob(&point_array(&xs))),
                (local("nmdl.position_y"), ion::blob(&point_array(&ys))),
                (local("nmdl.pressure"), ion::blob(&point_array(&pressure))),
            ]),
        ),
    ]);
    let read = grimoire::nbk::NbkStroke {
        points: xs.iter().zip(&ys).map(|(&x, &y)| (x as f64 + bx as f64, y as f64 + by as f64)).collect(),
        pressure: pressure.iter().map(|&p| (p as f64 as f32 / 4096.0).clamp(0.0, 1.0)).collect(),
        thickness,
        brush,
    };
    (value, read)
}

/// A story fragment's value: its name and its strokes (and, when given, an entry naming another story).
fn story(name: &str, strokes: &[Vec<u8>], also: Option<&str>) -> Vec<u8> {
    let mut items = strokes.to_vec();
    if let Some(other) = also {
        items.push(ion::structure(&[(176, ion::string(other))]));
    }
    ion::structure(&[(176, ion::string(name)), (146, ion::list(&items))])
}

fn page_value(content: &[Vec<u8>]) -> Vec<u8> {
    ion::structure(&[(local("nmdl.canvas_width"), ion::int(15624)), (local("nmdl.canvas_height"), ion::int(20832)), (141, ion::list(content))])
}

/// A Kindle notebook's `nbk`, as the Scribe writes one, and what it must read as. Each page names its stories
/// (`$176`), its last story names one more (found by the name it carries, not its id), every fifth page has a
/// stroke of its own in its content, and the symbol table sits among the fragments. Besides the pages in the
/// notebook's reading order: two template pages and a page in no order, each with ink, not read; and the deltas
/// table replaces the first page's first story and deletes the second page's.
/// The symbol table's fragment: YJ_symbols, then the notebook's own (LOCAL).
fn symtab() -> Vec<u8> {
    ion::fragment(
        S_SYMTAB,
        &ion::structure(&[
            (S_IMPORTS, ion::list(&[ion::structure(&[(S_NAME, ion::string("YJ_symbols")), (S_VERSION, ion::int(10)), (S_MAX_ID, ion::int(851))])])),
            (S_SYMBOLS, ion::list(&LOCAL.iter().map(|s| ion::string(s)).collect::<Vec<_>>())),
        ]),
    )
}

/// A fragments table's row.
fn row(id: &str, blob: &[u8]) -> Vec<u8> {
    sqlite::record(&[sqlite::Col::Text(id), sqlite::Col::Text("blob"), sqlite::Col::Blob(blob)])
}

/// The metadata fragment: the notebook's reading order, and its templates.
fn metadata(order: Vec<Vec<u8>>, templates: Vec<Vec<u8>>) -> Vec<u8> {
    let collections = ion::list(&[
        ion::structure(&[(178, ion::string("note_template_collection")), (170, ion::list(&templates))]),
        ion::structure(&[(178, ion::symbol(351)), (170, ion::list(&order))]),
    ]);
    ion::fragment(538, &ion::structure(&[(169, collections)]))
}

fn notebook(plan: &Plan, seed: u64) -> (Vec<u8>, Expect) {
    let mut rng = Rng(seed);
    let mut rows: Vec<Vec<u8>> = Vec::new();
    let symtab = symtab();
    let mut expect = Expect { pages: plan.pages, strokes_by_page: Vec::new(), points: 0, digest: 0 };
    let mut digest = Digest::new();
    let mut replaced_story: Option<Vec<u8>> = None;
    let mut order = Vec::new();
    for i in 0..plan.pages {
        let pid = format!("page-{i}");
        let mut content = Vec::new();
        let mut read: Vec<grimoire::nbk::NbkStroke> = Vec::new();
        if i % 5 == 0 {
            let (v, r) = stroke(&mut rng);
            content.push(v);
            read.push(r);
        }
        for k in 0..plan.stories_per_page {
            let name = format!("story-{i}-{k}");
            let last = k + 1 == plan.stories_per_page;
            let (values, strokes) = strokes_of(&mut rng, plan.strokes_per_story);
            let extra = format!("extra-{i}");
            rows.push(row(&name, &ion::fragment(259, &story(&name, &values, last.then_some(extra.as_str())))));
            if (i, k) == (0, 0) {
                rows.push(row("$ion_symbol_table", &symtab));
            }
            content.push(ion::structure(&[(176, ion::string(&name))]));
            if (i, k) == (0, 0) {
                // the delta's version is what reads
                let (values, strokes) = strokes_of(&mut rng, plan.strokes_per_story / 2 + 1);
                replaced_story = Some(ion::fragment(259, &story(&name, &values, last.then_some(extra.as_str()))));
                read.extend(strokes);
            } else if (i, k) != (1, 0) {
                read.extend(strokes);
            }
            if last {
                let (values, strokes) = strokes_of(&mut rng, 3);
                rows.push(row(&format!("x-{i}"), &ion::fragment(259, &story(&extra, &values, None))));
                if (i, k) != (1, 0) {
                    read.extend(strokes);
                }
            }
        }
        rows.push(row(&pid, &ion::fragment(260, &page_value(&content))));
        order.push(ion::string(&pid));
        digest.page(15624.0, 20832.0, read.len());
        for s in &read {
            digest.stroke(s);
            expect.points += s.points.len();
        }
        expect.strokes_by_page.push(read.len());
    }
    // pages that are not the notebook's: two templates and one in no order, each with ink of its own
    let mut templates = Vec::new();
    for id in ["tpl-0", "tpl-1", "loose"] {
        let (values, _) = strokes_of(&mut rng, 4);
        rows.push(row(&format!("s-{id}"), &ion::fragment(259, &story(&format!("s-{id}"), &values, None))));
        rows.push(row(id, &ion::fragment(260, &page_value(&[ion::structure(&[(176, ion::string(&format!("s-{id}")))])]))));
        if id != "loose" {
            templates.push(ion::string(id));
        }
    }
    rows.push(row("metadata", &metadata(order, templates)));
    let delta = |id: &str, blob: &[u8], deleted: i64| {
        sqlite::record(&[sqlite::Col::Text(id), sqlite::Col::Text("blob"), sqlite::Col::Blob(blob), sqlite::Col::Int(deleted)])
    };
    let deltas = vec![delta("story-0-0", &replaced_story.unwrap(), 0), delta("story-1-0", &[], 1)];
    let mut db = sqlite::Db::new();
    db.table("fragments", "CREATE TABLE fragments(id char(40), payload_type char(10), payload_value blob)", &rows);
    db.table(
        "local_delta_fragments",
        "CREATE TABLE local_delta_fragments(id char(40), payload_type char(10), payload_value blob, deleted smallint)",
        &deltas,
    );
    drop(rows);
    expect.digest = digest.0;
    (fingerprint(&db.bytes()), expect)
}

fn tmp_root(name: &str) -> std::path::PathBuf {
    let dir = std::env::var("GRIMOIRE_TEST_TMP").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    let root = dir.join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

// A notebook made here reads page for page as it was written: its reading order, its stories found by id and by
// the name they carry, the deltas over the fragments they replace, and nothing of its template pages.
#[test]
fn a_made_notebook_reads_as_it_was_written() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (file, expect) = notebook(&Plan { pages: 6, stories_per_page: 2, strokes_per_story: 5 }, 0x4E42_4B01);
    let nb = grimoire::nbk::nbk_notebook(&file).expect("the notebook reads");
    assert_eq!(nb.pages.len(), expect.pages);
    assert_eq!(nb.pages.iter().map(|p| p.strokes.len()).collect::<Vec<_>>(), expect.strokes_by_page);
    assert_eq!(nb.points, expect.points);
    assert_eq!(digest_of(&nb), expect.digest, "every stroke's points, pressure, thickness and brush");
}

/// A fresh data root with an import folder holding the `nbk` that `put` writes there; the import of that folder,
/// as the import child runs it, with the most it held at once. Returns the import's result, its peak, the folder
/// and the temporary directory (for the caller to remove).
fn import_measured(name: &str, put: impl FnOnce(&std::path::Path)) -> (i32, usize, std::path::PathBuf, std::path::PathBuf) {
    let tmp = tmp_root(name);
    let root = tmp.join("grimoire");
    let folder = root.join("import").join("A large Kindle notebook");
    std::fs::create_dir_all(&folder).unwrap();
    put(&folder.join("nbk"));
    assert_eq!(grimoire::prelude::store_init(root.to_str().unwrap()), 0);
    grimoire::prelude::store_set_device(300.0, 1860, 2480);
    let (rc, peak) = peak_of(|| grimoire::bgwork_template::bg_import_folder(folder.to_str().unwrap(), 300.0));
    (rc, peak, folder, tmp)
}

fn check_bound(peak: usize, size: usize) {
    let times = peak as f64 / size as f64;
    eprintln!("a notebook of {size} bytes: the import held at most {peak} bytes at once, {times:.2} times the file");
    assert!(times <= MAX_TIMES_FILE, "the import held {peak} bytes at once, {times:.2} times its {size}-byte file (at most {MAX_TIMES_FILE})");
}

// A large notebook imports, as the import child does it, holding at most MAX_TIMES_FILE times its file.
#[test]
fn a_large_notebook_imports_within_a_bound_of_its_size() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (file, expect) = notebook(&Plan { pages: 64, stories_per_page: 2, strokes_per_story: 120 }, 0x4E42_4B02);
    let size = file.len();
    let nb = grimoire::nbk::nbk_notebook(&file).expect("the notebook reads");
    assert_eq!(digest_of(&nb), expect.digest);
    drop(nb);

    let (rc, peak, folder, tmp) = import_measured("grimoire-nbk-memory", |nbk| std::fs::write(nbk, &file).unwrap());
    drop(file);
    assert_eq!(rc, 0, "the notebook imports");
    check_bound(peak, size);

    let mut list = Vec::new();
    grimoire::prelude::store_list(&mut list);
    assert_eq!(list.len(), 1);
    let nb = &list[0];
    assert_eq!(nb.npages() as usize, expect.pages);
    for (i, &want) in expect.strokes_by_page.iter().enumerate() {
        let mut page: Option<Box<grimoire::prelude::Page>> = None;
        assert_eq!(grimoire::prelude::store_load_page(nb, i as i32, nb.page_w, nb.page_h, &mut page), 0);
        assert_eq!(page.expect("the page reads").strokes.len(), want, "page {}'s strokes", i + 1);
    }
    assert!(!folder.exists(), "the folder moved to import/done");
    let _ = std::fs::remove_dir_all(&tmp);
}

// The same bound on a real notebook. The sample is not part of the repository (it is someone's writing):
// NBK_SAMPLE names one for a local run, as for test_nbk.rs.
#[test]
fn a_real_kindle_notebook_imports_within_the_bound() {
    let Ok(path) = std::env::var("NBK_SAMPLE") else { return };
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let size = std::fs::metadata(&path).expect("the sample is there").len() as usize;
    let (rc, peak, _, tmp) = import_measured("grimoire-nbk-memory-sample", |nbk| {
        std::fs::copy(&path, nbk).unwrap();
    });
    assert_eq!(rc, 0, "the notebook imports");
    check_bound(peak, size);
    let _ = std::fs::remove_dir_all(&tmp);
}

// ---- crafted files: the reader's guards ----

/// A small notebook for the guards' tests: these fragments (id, type, value) in this order, then the symbol
/// table and the reading order `pages`. Its database, before the fingerprint records, and the fragments
/// table's root page.
fn small_notebook(frags: &[(&str, u32, Vec<u8>)], pages: &[&str]) -> (Vec<u8>, u32) {
    let mut rows: Vec<Vec<u8>> = frags.iter().map(|(id, ftype, v)| row(id, &ion::fragment(*ftype, v))).collect();
    rows.push(row("$ion_symbol_table", &symtab()));
    rows.push(row("metadata", &metadata(pages.iter().map(|p| ion::string(p)).collect(), Vec::new())));
    let mut db = sqlite::Db::new();
    let root = db.table("fragments", "CREATE TABLE fragments(id char(40), payload_type char(10), payload_value blob)", &rows);
    (db.bytes(), root)
}

/// A content entry or story child naming the story `name`.
fn names(name: &str) -> Vec<u8> {
    ion::structure(&[(176, ion::string(name))])
}

/// Page n (from 1) of a database.
fn page_mut(db: &mut [u8], n: u32) -> &mut [u8] {
    let at = (n as usize - 1) * sqlite::PAGE;
    &mut db[at..at + sqlite::PAGE]
}

fn be16(b: &[u8], at: usize) -> usize {
    u16::from_be_bytes([b[at], b[at + 1]]) as usize
}

/// What reading the notebook in `db` gives, and how long it took (each crafted file here is refused in
/// milliseconds; without its guard, it takes from seconds to longer than anyone waits).
fn read_timed(db: &[u8]) -> (Result<grimoire::nbk::NbkNotebook, &'static str>, std::time::Duration) {
    let file = fingerprint(db);
    let t = std::time::Instant::now();
    let r = grimoire::nbk::nbk_notebook(&file);
    let took = t.elapsed();
    eprintln!("read in {took:?}: {}", r.as_ref().map_or_else(|e| e.to_string(), |nb| format!("{} page(s)", nb.pages.len())));
    (r, took)
}

/// A page naming one story, and the story: the notebook's fragments for the tests below.
fn one_page(story_value: Vec<u8>) -> Vec<(&'static str, u32, Vec<u8>)> {
    vec![("p", 260, page_value(&[names("s")])), ("s", 259, story_value)]
}

// A table's rows each have bytes of their own in the file: rows that claim more in all than the file holds (cells
// sharing their bytes) are not read, before any of them is copied.
#[test]
fn a_table_whose_rows_claim_more_than_the_file_holds_does_not_read() {
    let (mut db, root) = small_notebook(&one_page(story("s", &[], None)), &["p"]);
    assert_eq!(read_timed(&db).0.map(|nb| nb.pages.len()), Ok(1));
    // (its rows as they were, and the first row's cell named again and again after them)
    let leaf = page_mut(&mut db, root);
    assert_eq!(leaf[0], 0x0D, "the table is one leaf page");
    let (had, first) = (be16(leaf, 3), [leaf[8], leaf[9]]);
    let n = had + 1300;
    assert!(8 + 2 * n < be16(leaf, 5), "the pointers stay off the cells");
    leaf[3..5].copy_from_slice(&(n as u16).to_be_bytes());
    for i in had..n {
        leaf[8 + 2 * i..10 + 2 * i].copy_from_slice(&first);
    }
    assert_eq!(read_timed(&db).0.err(), Some("its fragments do not read"));
}

// A table's walk visits each page once: an overflow chain that comes back to a page it has been through is not
// read.
#[test]
fn an_overflow_chain_that_comes_back_does_not_read() {
    let long = ion::structure(&[(176, ion::string("s")), (146, ion::list(&[])), (local("nmdl.pressure"), ion::blob(&vec![7; 5 * sqlite::PAGE]))]);
    let mut frags = one_page(long);
    frags.reverse(); // (the long story first: its overflow pages are the file's first after page 1)
    let (mut db, _) = small_notebook(&frags, &["p"]);
    assert_eq!(read_timed(&db).0.map(|nb| nb.pages.len()), Ok(1));
    let first = page_mut(&mut db, 2);
    assert_eq!(first[..4], 3u32.to_be_bytes(), "page 2 is the story's first overflow page");
    first[..4].copy_from_slice(&2u32.to_be_bytes());
    assert_eq!(read_timed(&db).0.err(), Some("its fragments do not read"));
}

// The same for the table's B-tree: one whose interior page reaches a page a second time is not read.
#[test]
fn a_table_that_reaches_a_page_twice_does_not_read() {
    let ids: Vec<String> = (0..5).map(|k| format!("pad-{k}")).collect();
    let mut frags = one_page(story("s", &[], None));
    for id in &ids {
        frags.push((id.as_str(), 259, ion::structure(&[(176, ion::string(id)), (local("nmdl.pressure"), ion::blob(&[1; 1500]))])));
    }
    let (mut db, root) = small_notebook(&frags, &["p"]);
    assert_eq!(read_timed(&db).0.map(|nb| nb.pages.len()), Ok(1));
    // (its children as they were, and its first child named once more after them)
    let top = page_mut(&mut db, root);
    assert_eq!(top[0], 0x05, "the table's root is an interior page");
    let (had, first) = (be16(top, 3), [top[12], top[13]]);
    assert!(12 + 2 * (had + 1) < be16(top, 5), "the pointers stay off the cells");
    top[3..5].copy_from_slice(&(had as u16 + 1).to_be_bytes());
    top[12 + 2 * had..14 + 2 * had].copy_from_slice(&first);
    assert_eq!(read_timed(&db).0.err(), Some("its fragments do not read"));
}

// A page's walk through the stories it names has a budget: stories that name one another over and over use it up,
// and the notebook is not read (nor imported).
#[test]
fn stories_that_name_one_another_use_up_the_page_budget() {
    let again: Vec<Vec<u8>> = (0..16).map(|_| names("s")).collect();
    let (db, _) = small_notebook(&one_page(story("s", &again, None)), &["p"]);
    assert_eq!(read_timed(&db).0.err(), Some(grimoire::nbk::NBK_OVER_BUDGET));

    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let file = fingerprint(&db);
    let (rc, _, folder, tmp) = import_measured("grimoire-nbk-budget", |nbk| std::fs::write(nbk, &file).unwrap());
    assert_ne!(rc, 0, "the notebook is not imported");
    let mut list = Vec::new();
    grimoire::prelude::store_list(&mut list);
    assert!(list.is_empty(), "no notebook is made");
    assert!(folder.exists(), "the folder stays");
    let _ = std::fs::remove_dir_all(&tmp);
}

// And all the pages together have a budget, a multiple of the file: pages that each read one large story again
// use it up.
#[test]
fn pages_that_read_one_story_again_and_again_use_up_the_notebook_budget() {
    let large = ion::structure(&[(176, ion::string("s")), (146, ion::list(&[])), (local("nmdl.pressure"), ion::blob(&vec![7; 1 << 20]))]);
    let ids: Vec<String> = (0..80).map(|k| format!("p{k}")).collect();
    let mut frags: Vec<(&str, u32, Vec<u8>)> = ids.iter().map(|id| (id.as_str(), 260, page_value(&[names("s")]))).collect();
    frags.push(("s", 259, large));
    let order: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (db, _) = small_notebook(&frags, &order[..40]);
    assert_eq!(read_timed(&db).0.map(|nb| nb.pages.len()), Ok(40), "40 pages read it 40 times: within the budget");
    let (db, _) = small_notebook(&frags, &order);
    assert_eq!(read_timed(&db).0.err(), Some(grimoire::nbk::NBK_OVER_BUDGET));
}

// An Ion value nested past the reader's limit (64) does not read, however deep it goes (the reader recurses, and
// would run out of stack): here a page nested a hundred thousand lists deep is no page.
#[test]
fn an_ion_value_nested_past_the_limit_does_not_read() {
    // lists in lists, each header claiming the rest of the value: L=14 and a three-byte VarUInt
    let nested = |n: usize| {
        let mut out = Vec::with_capacity(4 * n);
        for i in 0..n {
            let rest = 4 * (n - i - 1);
            out.extend_from_slice(&[0xBE, (rest >> 14) as u8 & 0x7F, (rest >> 7) as u8 & 0x7F, 0x80 | (rest as u8 & 0x7F)]);
        }
        out
    };
    let deep_page = |n: usize| vec![("p", 260, page_value(&[nested(n), names("s")])), ("s", 259, story("s", &[], None))];
    let (db, _) = small_notebook(&deep_page(50), &["p"]);
    assert_eq!(read_timed(&db).0.map(|nb| nb.pages.len()), Ok(1), "50 deep reads");
    let (db, _) = small_notebook(&deep_page(100_000), &["p"]);
    assert_eq!(read_timed(&db).0.err(), Some("it holds no pages"));
}
