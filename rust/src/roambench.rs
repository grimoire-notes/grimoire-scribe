//! The roam benchmark (#606, docs/GRIMACS.md 4.9): Grimacs's org-roam timed over synthetic notes folders of 300,
//! 1,000 and 5,000 nodes, each operation on this machine and scaled to the Kindle (x20: a Cortex-A53 in 32-bit
//! mode; the Manta measured 10 to 25 times slower than an M-series Mac). Not part of the gate: run it with
//!
//! ```text
//! cd rust && GRIMOIRE_TEST_TMP=<a folder> cargo test --release --lib roam_bench -- --ignored --nocapture --test-threads=1
//! ```
//!
//! The notes are made from a fixed seed in GRIMOIRE_TEST_TMP (else the system's temporary folder): file nodes and
//! heading nodes (`:PROPERTIES:`/`:ID:`, `#+title:`, `#+filetags:`, `ROAM_ALIASES`, a few `ROAM_REFS`), about five
//! id links in each node's text aimed so that a few nodes have hundreds of backlinks, one note in twelve a `.md`
//! node, notes in folders, five long notes of about 3,000 lines of Org markup, and titles from a word list (some
//! accented, some not Latin). Each operation is timed as Grimacs runs it, keys through `grimacs_key` on a
//! 1860x2480 screen (the Scribe's), the median of several runs; drawing is counted, the panel's own refresh is not
//! (the host has none): the table's last column says what each one asks the panel to refresh.

use crate::grimacs::{cur, grimacs_enter, grimacs_init, grimacs_key, grimacs_key_up, grimacs_probe, st};
use crate::prelude::*;
use crate::roam::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The screen the bench draws on: the Kindle Scribe's.
const W: i32 = 1860;
const H: i32 = 2480;
/// The Kindle's time for this machine's: the Cortex-A53 in 32-bit mode, about 20 times as long.
const KINDLE_X: f64 = 20.0;

const C: i32 = KEYMOD_CTRL;
const RET: i32 = 28;
const S: i32 = KEYMOD_SHIFT;

// ---- the notes ----

/// A fixed sequence of numbers (Knuth's MMIX LCG).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn unit(&mut self) -> f64 {
        (self.next() & 0xFF_FFFF) as f64 / 16_777_216.0
    }
}

const WORDS: &[&str] = &[
    "harbour", "garden", "lantern", "meadow", "river", "stone", "winter", "orchard", "café", "naïve", "über", "señor",
    "fjord", "crème", "Zürich", "ブラウニー", "東京", "Привет", "θάλασσα", "mountain", "letter", "kitchen", "bridge",
    "candle", "forest", "island", "journal", "market", "notebook", "piano", "quarry", "saddle", "tide", "valley",
    "window", "yarn", "anchor", "basket", "compass", "drift", "ember", "feather", "glacier", "hollow", "ink", "jasmine",
    "kettle", "linen", "mirror", "needle", "ocean", "pepper", "quill", "raven", "spindle", "thistle", "umbra", "velvet",
    "willow", "zephyr", "año", "façade", "smörgås", "Kraków", "Ελλάδα", "Москва", "雪", "山", "海辺",
];
const TAGS: &[&str] = &["project", "idea", "reading", "music", "garden", "work", "travel", "draft"];

/// A node of the corpus: its id, title and file.
struct NodeSpec {
    id: String,
    title: String,
    file: usize,
}

/// A note of the corpus: its path in Notes, Markdown or Org, a long note, its nodes.
struct FileSpec {
    rel: String,
    md: bool,
    long: bool,
    nodes: Vec<usize>,
}

/// The notes made: their nodes and files, and what the bench aims at.
struct Corpus {
    nodes: Vec<NodeSpec>,
    files: Vec<FileSpec>,
    /// the node with the most backlinks (node 0, by the aim's skew) and how many it has
    top: usize,
    top_links: usize,
    /// a short note with an id link in it: its path, and a place inside the link
    link_src: (String, usize),
    /// the long notes' paths
    long: Vec<String>,
    /// a short note for saves and the one-file revalidation
    short: String,
}

fn id_of(r: &mut Lcg) -> String {
    let (a, b, c, d) = (r.next() as u32, r.next() as u16, r.next() as u16 & 0xFFF, r.next() as u16 & 0xFFF);
    let e = (r.next() << 16) ^ r.next();
    format!("{a:08X}-{b:04X}-4{c:03X}-8{d:03X}-{:012X}", e & 0xFFFF_FFFF_FFFF)
}

fn title_of(r: &mut Lcg) -> String {
    let n = 2 + r.below(2);
    let words: Vec<&str> = (0..n).map(|_| WORDS[r.below(WORDS.len())]).collect();
    let mut t = words.join(" ");
    if let Some(c) = t.chars().next() {
        let up: String = c.to_uppercase().collect();
        t.replace_range(..c.len_utf8(), &up);
    }
    t
}

/// A link's target, skewed toward the first nodes (u squared): node 0 gets hundreds at 5,000.
fn aim(r: &mut Lcg, n: usize, not: usize) -> usize {
    loop {
        let u = r.unit();
        let i = ((n as f64) * u * u) as usize;
        if i != not && i < n {
            return i;
        }
    }
}

/// A paragraph of words with `links` links in it, in the note's dialect.
fn para(r: &mut Lcg, c: &[NodeSpec], md: bool, me: usize, links: usize, out: &mut String) {
    for k in 0..links {
        for _ in 0..(3 + r.below(6)) {
            out.push_str(WORDS[r.below(WORDS.len())]);
            out.push(' ');
        }
        let t = aim(r, c.len(), me);
        if md {
            out.push_str(&format!("[{}](id:{})", c[t].title, c[t].id));
        } else {
            out.push_str(&format!("[[id:{}][{}]]", c[t].id, c[t].title));
        }
        out.push_str(if k % 2 == 1 { ".\n" } else { ", " });
    }
    out.push('\n');
}

/// The drawer of an Org node.
fn drawer(r: &mut Lcg, n: &NodeSpec, i: usize, out: &mut String) {
    out.push_str(":PROPERTIES:\n");
    out.push_str(&format!(":ID:       {}\n", n.id));
    if i % 10 == 3 {
        let a = WORDS[r.below(WORDS.len())];
        out.push_str(&format!(":ROAM_ALIASES: \"{} {}\" {}\n", a, WORDS[r.below(WORDS.len())], WORDS[r.below(WORDS.len())]));
    }
    if i % 20 == 7 {
        out.push_str(&format!(":ROAM_REFS: https://example.org/ref/{i}\n"));
    }
    out.push_str(":END:\n");
}

/// A long note's text: about 3,000 lines of Org markup, its own node and `heads` heading nodes, links all through.
fn long_text(r: &mut Lcg, c: &[NodeSpec], f: &FileSpec, out: &mut String) {
    let me = f.nodes[0];
    drawer(r, &c[me], me, out);
    out.push_str(&format!("#+title: {}\n#+STARTUP: indent\n#+filetags: :long:reading:\n\n", c[me].title));
    let heads = &f.nodes[1..];
    let per = 2990 / heads.len().max(1);
    for (k, &h) in heads.iter().enumerate() {
        let start = out.matches('\n').count();
        out.push_str(&format!("* {} :{}:\n", c[h].title, TAGS[k % TAGS.len()]));
        drawer(r, &c[h], h, out);
        let mut line = 0usize;
        while out.matches('\n').count() - start < per {
            line += 1;
            match line % 23 {
                0 => out.push_str(&format!("** TODO {} [/]\n", WORDS[r.below(WORDS.len())])),
                5 => out.push_str("- [ ] a task to do\n- [X] a task done\n- a plain item with *bold* and /italic/\n"),
                9 => out.push_str("| name | count | note |\n|------+-------+------|\n| one  |    12 | =x=  |\n| two  |     3 | ~y~  |\n"),
                14 => out.push_str("#+begin_src rust\nfn main() {\n    println!(\"[[id:none]]\");\n}\n#+end_src\n"),
                18 => out.push_str(&format!("*** {} :{}:\n", WORDS[r.below(WORDS.len())], TAGS[line % TAGS.len()])),
                _ => {
                    for _ in 0..(6 + r.below(6)) {
                        let w = WORDS[r.below(WORDS.len())];
                        match r.below(12) {
                            0 => out.push_str(&format!("*{w}* ")),
                            1 => out.push_str(&format!("/{w}/ ")),
                            2 => out.push_str(&format!("={w}= ")),
                            _ => {
                                out.push_str(w);
                                out.push(' ');
                            }
                        }
                    }
                    if line % 4 == 0 {
                        let t = aim(r, c.len(), h);
                        out.push_str(&format!("see [[id:{}][{}]]", c[t].id, c[t].title));
                    }
                    out.push('\n');
                }
            }
        }
    }
}

/// The notes folder of about `n` nodes made in `notes` (emptied first), from a fixed seed.
fn make_corpus(notes: &Path, n: usize) -> Corpus {
    let _ = std::fs::remove_dir_all(notes);
    for d in ["", "projects", "daily", "archive/2025", "people"] {
        std::fs::create_dir_all(notes.join(d)).unwrap();
    }
    let mut r = Lcg(0x606 + n as u64);
    let mut nodes: Vec<NodeSpec> = Vec::new();
    let mut files: Vec<FileSpec> = Vec::new();
    // the long notes' nodes: one each and 19 headings each
    let long_nodes = 5 * 20;
    let mut stamp: u64 = 20250101090000;
    while nodes.len() + long_nodes < n {
        let fi = files.len();
        let md = fi % 12 == 5;
        let heads = if md { 0 } else { [0, 0, 1, 1, 2, 3][r.below(6)] };
        let mut ids = Vec::new();
        for _ in 0..=heads {
            ids.push(nodes.len());
            nodes.push(NodeSpec { id: id_of(&mut r), title: title_of(&mut r), file: fi });
        }
        let title = &nodes[ids[0]].title;
        let dir = match fi % 10 {
            _ if fi == 0 => "",
            3 | 7 => "projects/",
            5 => "daily/",
            8 => "archive/2025/",
            9 => "people/",
            _ => "",
        };
        stamp += 1;
        let rel = if dir == "daily/" { format!("daily/2025-{:02}-{:02}-{fi}.org", 1 + fi % 12, 1 + fi % 28) } else { format!("{dir}{stamp}-{}.{}", roam_slug(title), if md { "md" } else { "org" }) };
        files.push(FileSpec { rel, md, long: false, nodes: ids });
    }
    let mut long = Vec::new();
    for k in 0..5 {
        let fi = files.len();
        let mut ids = Vec::new();
        for h in 0..20 {
            ids.push(nodes.len());
            let title = if h == 0 { format!("Long note {}", k + 1) } else { title_of(&mut r) };
            nodes.push(NodeSpec { id: id_of(&mut r), title, file: fi });
        }
        let rel = format!("long-{}.org", k + 1);
        long.push(rel.clone());
        files.push(FileSpec { rel, md: false, long: true, nodes: ids });
    }
    // the texts
    let mut link_src = (String::new(), 0);
    for f in &files {
        let mut t = String::new();
        if f.long {
            long_text(&mut r, &nodes, f, &mut t);
        } else if f.md {
            let me = f.nodes[0];
            t.push_str(&format!("---\nid: {}\ntitle: {}\n", nodes[me].id, nodes[me].title));
            if me % 3 == 0 {
                t.push_str(&format!("roam_aliases: [\"{}\", \"{}\"]\n", WORDS[r.below(WORDS.len())], WORDS[r.below(WORDS.len())]));
            }
            t.push_str(&format!("tags: #{} #{}\n---\n\n", TAGS[me % TAGS.len()], TAGS[(me / 3) % TAGS.len()]));
            para(&mut r, &nodes, true, me, 5, &mut t);
        } else {
            let me = f.nodes[0];
            drawer(&mut r, &nodes[me], me, &mut t);
            t.push_str(&format!("#+title: {}\n", nodes[me].title));
            if me % 2 == 0 {
                t.push_str(&format!("#+filetags: :{}:{}:\n", TAGS[me % TAGS.len()], TAGS[(me / 2) % TAGS.len()]));
            }
            t.push('\n');
            if link_src.0.is_empty() && f.nodes.len() == 1 {
                link_src = (f.rel.clone(), t.len() + 4);
            }
            para(&mut r, &nodes, false, me, 5, &mut t);
            for (k, &h) in f.nodes[1..].iter().enumerate() {
                let tag = if k % 2 == 0 { format!(" :{}:", TAGS[h % TAGS.len()]) } else { String::new() };
                t.push_str(&format!("* {}{tag}\n", nodes[h].title));
                drawer(&mut r, &nodes[h], h, &mut t);
                para(&mut r, &nodes, false, h, 5, &mut t);
            }
            if me % 4 == 1 {
                t.push_str("* Notes without a node\nA few words, and https://example.org/ref/7 too.\n");
            }
        }
        std::fs::write(notes.join(&f.rel), t).unwrap();
    }
    // the link source's link: `[[id:` begins 4 bytes before the place taken (the paragraph's first words come first)
    let text = std::fs::read_to_string(notes.join(&link_src.0)).unwrap();
    let at = text[link_src.1..].find("[[id:").unwrap() + link_src.1 + 6;
    link_src.1 = at;
    let short = files.iter().find(|f| !f.md && !f.long && f.nodes.len() == 2 && f.rel != link_src.0).unwrap().rel.clone();
    let mut c = Corpus { nodes, files, top: 0, top_links: 0, link_src, long, short };
    // the most linked: counted as the index counts them
    roam_sync_now(u32::MAX);
    let (best, count) = (0..c.nodes.len().min(8)).map(|i| (i, roam_backlinks_count(&c.nodes[i].id))).max_by_key(|&(_, k)| k).unwrap();
    c.top = best;
    c.top_links = count;
    c
}

fn roam_backlinks_count(id: &str) -> usize {
    let mut o = String::new();
    roam_probe(&format!("backlinks.{id}"), &mut o, 64);
    o.parse().unwrap_or(0)
}

// ---- timing ----

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v.is_empty() {
        0.0
    } else {
        v[v.len() / 2]
    }
}

/// One operation's numbers at one size: this machine's ms (median), and what it asks the panel to refresh.
#[derive(Clone, Default)]
struct Cell {
    mac: f64,
    refresh: String,
}

/// The refreshes presented (app_presents_log): by mode, the share of the screen they covered together (each
/// present's rect counted, so two presents of one rect count twice).
fn refresh_of(log: &[(Rect, RefreshMode)]) -> String {
    if log.is_empty() {
        return "none".into();
    }
    let mut out = Vec::new();
    for (mode, name) in [(RefreshMode::Fast, "fast"), (RefreshMode::Ui, "gray"), (RefreshMode::Full, "full"), (RefreshMode::Clean, "clean")] {
        let px: f64 = log.iter().filter(|(_, m)| *m == mode).map(|(r, _)| r.w as f64 * r.h as f64).sum();
        if px > 0.0 {
            out.push(format!("{name} {:.0}%", px / (W as f64 * H as f64) * 100.0));
        }
    }
    out.join(" ")
}

// ---- Grimacs, driven as the runner drives it ----

fn ev_of(code: i32, mods: i32) -> InEvent {
    InEvent { value: code, key_mods: mods as u32, ..Default::default() }
}

fn key(a: &mut App, code: i32, mods: i32) {
    let ev = ev_of(code, mods);
    grimacs_key(a, &ev);
    grimacs_key_up(a, &ev);
    app_flush(a);
}

/// A key timed (its handling and drawing; the panel's own work, none on the host, not), and the refreshes it asked
/// for.
fn timed(a: &mut App, code: i32, mods: i32) -> (f64, String) {
    app_flush(a);
    let ev = ev_of(code, mods);
    app_presents_log(true);
    let t = Instant::now();
    grimacs_key(a, &ev);
    let dt = ms(t);
    grimacs_key_up(a, &ev);
    app_flush(a);
    (dt, refresh_of(&app_presents_log(false)))
}

const LETTERS: [i32; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];

fn code_of(c: char) -> (i32, i32) {
    match c {
        'a'..='z' => (LETTERS[(c as u8 - b'a') as usize], 0),
        'A'..='Z' => (LETTERS[(c as u8 - b'A') as usize], KEYMOD_SHIFT),
        ' ' => (57, 0),
        '-' => (12, 0),
        '1'..='9' => (c as i32 - '1' as i32 + 2, 0),
        '0' => (11, 0),
        _ => panic!("{c}"),
    }
}

fn typ(a: &mut App, text: &str) {
    for c in text.chars() {
        let (k, m) = code_of(c);
        key(a, k, m);
    }
}

fn probe(a: &mut App, k: &str) -> String {
    let mut o = String::new();
    grimacs_probe(a, k, &mut o, 1 << 16);
    o
}

/// Grimacs in front on the start screen over `root` (its grimacs.ini left out, so no buffer comes back), the index
/// current.
fn app_on(root: &Path) -> App {
    let _ = std::fs::remove_file(root.join("grimacs.ini"));
    let mut a = App { w: W, h: H, dpi: 300.0, scr: ScreenId::Grimacs, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, W, H), 0);
    settings_default(&mut a.settings);
    grimacs_init(&mut a);
    st(&mut a).open = true;
    grimacs_enter(&mut a);
    roam_sync_now(u32::MAX);
    app_flush(&mut a);
    a
}

/// Note `rel` visited at `at`, drawn.
fn visit(a: &mut App, rel: &str, at: usize) {
    assert!(crate::grimacscmd::visit(a, rel, crate::grimacscmd::Place::At(at)), "{rel}");
    app_flush(a);
}

// ---- the operations ----

const RUNS: usize = 7;
const COLD_RUNS: usize = 3;

/// Every step of the index's pass to its end: the total, the slowest step and what it did, the steps.
fn pass(budget_steps: usize) -> (f64, (f64, &'static str), usize) {
    let (mut total, mut worst, mut n) = (0.0, (0.0f64, ""), 0);
    // (GRIMOIRE_BENCH_STEPS=<ms>: each step slower than that printed, with what it did)
    let trace: Option<f64> = std::env::var("GRIMOIRE_BENCH_STEPS").ok().and_then(|v| v.parse().ok());
    loop {
        let t = Instant::now();
        let more = roam_step();
        let dt = ms(t);
        if trace.is_some_and(|m| dt > m) {
            eprintln!("  step {n}: {dt:.3} ms, {}", crate::roamindex::roamindex_step_kind());
        }
        total += dt;
        if dt > worst.0 {
            worst = (dt, crate::roamindex::roamindex_step_kind());
        }
        n += 1;
        if !more || n > budget_steps {
            return (total, worst, n);
        }
    }
}

/// The slowest steps' median, and what the slowest of them did.
fn worst_of(v: &[(f64, &'static str)]) -> (Vec<f64>, String) {
    let kind = v.iter().max_by(|a, b| a.0.partial_cmp(&b.0).unwrap()).map_or("", |w| w.1);
    (v.iter().map(|w| w.0).collect(), kind.to_string())
}

/// The numbers at one size, by operation.
fn bench_size(n: usize) -> (Vec<(&'static str, Cell)>, Corpus) {
    let base = std::env::var("GRIMOIRE_TEST_TMP").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    let root = base.join(format!("roam-bench-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(store_init(root.to_str().unwrap()), 0);
    let notes = root.join("notes");
    let corpus = make_corpus(&notes, n);
    let cache = root.join("roam-index.ini");
    let mut out: Vec<(&'static str, Cell)> = Vec::new();
    let mut put = |name: &'static str, mut v: Vec<f64>, refresh: String| out.push((name, Cell { mac: median(&mut v), refresh }));

    // the index: cold (no cache), its slowest step; loaded warm; a pass with nothing changed, with one note changed
    let (mut cold, mut cold_worst, mut steps) = (Vec::new(), Vec::new(), 0);
    for _ in 0..COLD_RUNS {
        let _ = std::fs::remove_file(&cache);
        crate::roamindex::roamindex_forget();
        let (t, w, k) = pass(1_000_000);
        cold.push(t);
        cold_worst.push(w);
        steps = k;
        assert!(roam_complete() && cache.exists());
    }
    put("index cold: total", cold, format!("{steps} steps"));
    let (w, kind) = worst_of(&cold_worst);
    put("index cold: slowest step", w, kind);
    let (mut load, mut load_worst, mut load_steps, mut rev, mut rev_worst) = (Vec::new(), Vec::new(), 0, Vec::new(), Vec::new());
    for _ in 0..RUNS {
        crate::roamindex::roamindex_forget();
        // (the load's steps: each one "load"; the first step after them is the pass's)
        let (mut total, mut worst, mut k) = (0.0, 0.0f64, 0);
        loop {
            let t = Instant::now();
            roam_step();
            let dt = ms(t);
            if crate::roamindex::roamindex_step_kind() != "load" {
                break;
            }
            total += dt;
            worst = worst.max(dt);
            k += 1;
        }
        load.push(total);
        load_worst.push(worst);
        load_steps = k;
        let (t, w, _) = pass(1_000_000);
        rev.push(t);
        rev_worst.push(w);
    }
    put("index warm: cache loaded, total", load, format!("{} KiB, {load_steps} steps", std::fs::metadata(&cache).map_or(0, |m| m.len() / 1024)));
    put("index warm: slowest load step", load_worst, String::new());
    put("pass, nothing changed: total", rev, String::new());
    let (w, kind) = worst_of(&rev_worst);
    put("pass, nothing changed: slowest step", w, kind);
    for (name, rel) in [("pass, one note changed: slowest step", corpus.short.clone()), ("pass, a long note changed: slowest step", corpus.long[2].clone())] {
        let path = notes.join(&rel);
        let orig = std::fs::read_to_string(&path).unwrap();
        let mut worst = Vec::new();
        for k in 0..RUNS {
            std::fs::write(&path, format!("{orig}One more line {k}, [[id:{}][a link]].\n", corpus.nodes[k].id)).unwrap();
            roam_revalidate();
            let (_, w, _) = pass(1_000_000);
            worst.push(w);
        }
        std::fs::write(&path, &orig).unwrap();
        roam_revalidate();
        pass(1_000_000);
        let (w, kind) = worst_of(&worst);
        put(name, w, kind);
    }

    // node-find: opened (C-c n f), then each character of "harbou" typed
    let (mut open, mut typed, mut typed_worst, mut rf_open, mut rf_typed) = (Vec::new(), Vec::new(), Vec::new(), String::new(), String::new());
    let mut a = app_on(&root);
    for _ in 0..RUNS {
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        let (t, rf) = timed(&mut a, 33, 0);
        open.push(t);
        rf_open = rf;
        assert!(probe(&mut a, "mini").starts_with("Node: "));
        let mut worst = 0.0f64;
        for ch in "harbou".chars() {
            let (k, m) = code_of(ch);
            let (t, rf) = timed(&mut a, k, m);
            typed.push(t);
            worst = worst.max(t);
            rf_typed = rf;
        }
        typed_worst.push(worst);
        key(&mut a, 34, C);
    }
    put("node-find: opened", open, rf_open);
    put("node-find: a character typed", typed, rf_typed);
    put("node-find: slowest of 6 characters", typed_worst, String::new());
    // node-find closed (C-g)
    let mut close = Vec::new();
    let mut rf_close = String::new();
    for _ in 0..RUNS {
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        key(&mut a, 33, 0);
        let (t, rf) = timed(&mut a, 34, C);
        close.push(t);
        rf_close = rf;
    }
    put("node-find: closed (C-g)", close, rf_close);
    // node-find opened as Grimacs opens, its pass not run yet (the cache loaded)
    let mut fresh = Vec::new();
    let mut rf_fresh = String::new();
    for _ in 0..RUNS {
        let _ = std::fs::remove_file(root.join("grimacs.ini"));
        let mut a = App { w: W, h: H, dpi: 300.0, scr: ScreenId::Grimacs, ..Default::default() };
        assert_eq!(canvas_init(&mut a.screen, W, H), 0);
        settings_default(&mut a.settings);
        grimacs_init(&mut a);
        st(&mut a).open = true;
        grimacs_enter(&mut a);
        app_flush(&mut a);
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        let (t, rf) = timed(&mut a, 33, 0);
        fresh.push(t);
        rf_fresh = rf;
        key(&mut a, 34, C);
        roam_sync_now(u32::MAX);
    }
    put("node-find: opened at once on entering", fresh, rf_fresh);

    // node-insert: C-c n i, "harbou", RET: the link put in
    let mut ins = Vec::new();
    let mut rf_ins = String::new();
    for _ in 0..RUNS {
        let mut a = app_on(&root);
        visit(&mut a, &corpus.short, 0);
        let n = cur(&mut a).doc.buf.len();
        cur(&mut a).doc.buf.set_caret(n, false);
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        key(&mut a, 23, 0);
        typ(&mut a, "harbou");
        let (t, rf) = timed(&mut a, RET, 0);
        assert!(probe(&mut a, "text").contains("[[id:"));
        ins.push(t);
        rf_ins = rf;
        // (the note as it was: its edit not saved)
        st(&mut a).bufs.iter_mut().for_each(|b| b.dirty = false);
    }
    put("node-insert: picked, link put in", ins, rf_ins);

    // an id link followed (RET on it): the node's buffer shown
    let mut fol = Vec::new();
    let mut rf_fol = String::new();
    for _ in 0..RUNS {
        let mut a = app_on(&root);
        visit(&mut a, &corpus.link_src.0, corpus.link_src.1);
        let (t, rf) = timed(&mut a, RET, 0);
        assert_ne!(probe(&mut a, "file"), corpus.link_src.0, "followed");
        fol.push(t);
        rf_fol = rf;
    }
    put("id link followed (RET)", fol, rf_fol);

    // the backlinks buffer of the most linked node (C-c n l)
    let mut bl = Vec::new();
    let mut rf_bl = String::new();
    let top_rel = corpus.files[corpus.nodes[corpus.top].file].rel.clone();
    for _ in 0..RUNS {
        let mut a = app_on(&root);
        visit(&mut a, &top_rel, 0);
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        let (t, rf) = timed(&mut a, 38, 0);
        assert_eq!(probe(&mut a, "buffer"), "*org-roam*");
        bl.push(t);
        rf_bl = rf;
    }
    put("backlinks buffer (C-c n l), most linked", bl, rf_bl);
    let top_id = corpus.nodes[corpus.top].id.clone();
    let mut blt = Vec::new();
    for _ in 0..RUNS {
        let t = Instant::now();
        assert!(crate::roam::roam_backlinks_text(&top_id).is_some());
        blt.push(ms(t));
    }
    put("backlinks: its text alone (query, previews)", blt, String::new());

    // the rest of the backlinks buffer built on idle steps (#612), its slowest step; TAB on Backlinks (a fold of
    // all of it) and TAB again
    let (mut rest, mut fold, mut unfold) = (Vec::new(), Vec::new(), Vec::new());
    let (mut rf_fold, mut rf_unfold, mut rest_steps) = (String::new(), String::new(), 0);
    for _ in 0..RUNS {
        let mut a = app_on(&root);
        visit(&mut a, &top_rel, 0);
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        key(&mut a, 38, 0);
        let mut worst = 0f64;
        rest_steps = 0;
        while !cur(&mut a).roam.as_ref().is_none_or(|r| r.built()) {
            let t = Instant::now();
            crate::grimacsroambuf::step(&mut a);
            worst = worst.max(ms(t));
            rest_steps += 1;
        }
        rest.push(worst);
        let at = cur(&mut a).doc.buf.text().find("Backlinks (").unwrap();
        cur(&mut a).doc.buf.set_caret(at, false);
        let (t, rf) = timed(&mut a, 15, 0);
        assert!(!cur(&mut a).doc.buf.hidden().is_empty());
        fold.push(t);
        rf_fold = rf;
        let (t, rf) = timed(&mut a, 15, 0);
        unfold.push(t);
        rf_unfold = rf;
    }
    put("roam buffer: the rest, slowest step", rest, format!("{rest_steps} steps"));
    put("roam buffer: a fold (TAB on Backlinks)", fold, rf_fold);
    put("roam buffer: shown again (TAB)", unfold, rf_unfold);

    // unlinked references (org-roam-unlinked-references-section listed): the search's idle steps, all and the
    // slowest
    let (mut ul, mut ul_worst) = (Vec::new(), Vec::new());
    let mut ul_note = String::new();
    for _ in 0..COLD_RUNS {
        let mut a = app_on(&root);
        {
            use crate::grimacsinit::RoamSection::*;
            std::rc::Rc::make_mut(&mut st(&mut a).config).vars.roam_sections = vec![Backlinks { unique: false }, Reflinks, Unlinked];
        }
        visit(&mut a, &top_rel, 0);
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        key(&mut a, 38, 0);
        crate::grimacsroambuf::finish(&mut a);
        let (mut worst, mut k) = (0f64, 0);
        let t0 = Instant::now();
        loop {
            let t = Instant::now();
            let more = crate::grimacsroambuf::step(&mut a);
            worst = worst.max(ms(t));
            k += 1;
            if !more {
                break;
            }
        }
        ul.push(ms(t0));
        ul_worst.push(worst);
        let text = cur(&mut a).doc.buf.text().to_string();
        let head = text.rfind("Unlinked References").map_or("", |i| text[i..].lines().next().unwrap_or(""));
        ul_note = format!("{k} steps, {head}");
    }
    put("unlinked references: total", ul, ul_note);
    put("unlinked references: slowest step", ul_worst, String::new());

    // a save (C-x C-s) of a short note, and the index told of it; a long note's reindex; the next query after one
    let (mut save, mut reix, mut reix_long, mut next_q) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut rf_save = String::new();
    {
        let mut a = app_on(&root);
        visit(&mut a, &corpus.short, 0);
        let path = notes.join(&corpus.short);
        let orig = std::fs::read_to_string(&path).unwrap();
        for _ in 0..RUNS {
            let n = cur(&mut a).doc.buf.len();
            cur(&mut a).doc.buf.set_caret(n, false);
            typ(&mut a, "a");
            key(&mut a, 45, C);
            let (t, rf) = timed(&mut a, 31, C);
            assert_eq!(probe(&mut a, "dirty"), "0");
            save.push(t);
            rf_save = rf;
        }
        std::fs::write(&path, &orig).unwrap();
        for k in 0..RUNS {
            let text = format!("{orig}More, [[id:{}][a link]].\n", corpus.nodes[k].id);
            let t = Instant::now();
            roam_note_saved(&corpus.short, &text);
            reix.push(ms(t));
            let t = Instant::now();
            assert!(roam_node(&corpus.nodes[corpus.top].id).is_some());
            next_q.push(ms(t));
        }
        roam_note_saved(&corpus.short, &orig);
        let lrel = &corpus.long[1];
        let lorig = std::fs::read_to_string(notes.join(lrel)).unwrap();
        for k in 0..RUNS {
            let text = format!("{lorig}More, [[id:{}][a link]].\n", corpus.nodes[k].id);
            let t = Instant::now();
            roam_note_saved(lrel, &text);
            reix_long.push(ms(t));
        }
        roam_note_saved(lrel, &lorig);
        roam_revalidate();
        pass(1_000_000);
    }
    put("save (C-x C-s) of a short note", save, rf_save);
    put("save's reindex: a short note", reix, String::new());
    put("save's reindex: a long note", reix_long, String::new());
    put("the next query after a reindex", next_q, String::new());

    // a typed character in the middle of a long note (org-pretty and org-indent on), and a page down there
    let (mut ch, mut pg) = (Vec::new(), Vec::new());
    let (mut rf_ch, mut rf_pg) = (String::new(), String::new());
    {
        let mut a = app_on(&root);
        let lrel = corpus.long[0].clone();
        let text = std::fs::read_to_string(notes.join(&lrel)).unwrap();
        // (the middle: the end of a paragraph line there)
        let half = (0..=text.len() / 2).rev().find(|&k| text.is_char_boundary(k)).unwrap_or(0);
        let mid = text[half..].find('\n').unwrap() + half;
        visit(&mut a, &lrel, mid);
        assert_eq!(probe(&mut a, "pretty"), "1");
        assert_eq!(probe(&mut a, "indent"), "1");
        for _ in 0..RUNS * 3 {
            let (t, rf) = timed(&mut a, 30, 0);
            ch.push(t);
            rf_ch = rf;
        }
        cur(&mut a).doc.buf.set_caret(mid, false);
        for _ in 0..RUNS {
            let (t, rf) = timed(&mut a, 47, C);
            pg.push(t);
            rf_pg = rf;
        }
        st(&mut a).bufs.iter_mut().for_each(|b| b.dirty = false);
    }
    put("long note: a character typed (middle)", ch, rf_ch);
    put("long note: a page down (C-v)", pg, rf_pg);

    // org-roam-extract-subtree on a long note (a heading in its middle): the path's RET, the note written, the
    // source cut and saved; org-roam-refile of that heading to another long note's node: the node's RET
    let (mut ext, mut rfl) = (Vec::new(), Vec::new());
    let (mut rf_ext, mut rf_rfl) = (String::new(), String::new());
    {
        let lrel = corpus.long[3].clone();
        let lorig = std::fs::read_to_string(notes.join(&lrel)).unwrap();
        let heads: Vec<usize> = lorig.match_indices("\n* ").map(|(k, _)| k + 1).collect();
        let mid = heads[heads.len() / 2] + 2;
        let mx = |a: &mut App, name: &str| {
            key(a, 45, KEYMOD_ALT);
            typ(a, name);
            key(a, RET, 0);
        };
        for _ in 0..RUNS {
            let mut a = app_on(&root);
            visit(&mut a, &lrel, mid);
            mx(&mut a, "org-roam-extract-subtree");
            let path = probe(&mut a, "mini.input");
            let (t, rf) = timed(&mut a, RET, 0);
            assert!(notes.join(&path).exists(), "{path}");
            ext.push(t);
            rf_ext = rf;
            let _ = std::fs::remove_file(notes.join(&path));
            roam_note_gone(&path);
            std::fs::write(notes.join(&lrel), &lorig).unwrap();
            roam_note_saved(&lrel, &lorig);
        }
        for _ in 0..RUNS {
            let mut a = app_on(&root);
            visit(&mut a, &lrel, mid);
            let n0 = cur(&mut a).doc.buf.len();
            mx(&mut a, "org-roam-refile");
            typ(&mut a, "Long note 5");
            let (t, rf) = timed(&mut a, RET, 0);
            assert!(cur(&mut a).doc.buf.len() < n0, "moved");
            rfl.push(t);
            rf_rfl = rf;
            // (neither note saved: the next run reads them as they were)
            st(&mut a).bufs.iter_mut().for_each(|b| b.dirty = false);
        }
    }
    put("extract-subtree: a long note's heading (RET)", ext, rf_ext);
    put("refile: a long note's heading (RET)", rfl, rf_rfl);

    // capture: C-c n f with a new title, RET (the [Create] row); then C-c C-c
    let (mut cap, mut fin) = (Vec::new(), Vec::new());
    let (mut rf_cap, mut rf_fin) = (String::new(), String::new());
    let mut made = Vec::new();
    for k in 0..RUNS {
        let mut a = app_on(&root);
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        key(&mut a, 33, 0);
        typ(&mut a, "Qqzx");
        typ(&mut a, &String::from((b'a' + k as u8) as char));
        let (t, rf) = timed(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "capture"), "1");
        cap.push(t);
        rf_cap = rf;
        made.push(probe(&mut a, "file"));
        typ(&mut a, "words");
        key(&mut a, 46, C);
        let (t, rf) = timed(&mut a, 46, C);
        assert_eq!(probe(&mut a, "capture"), "0");
        fin.push(t);
        rf_fin = rf;
    }
    for rel in made {
        let _ = std::fs::remove_file(notes.join(&rel));
        roam_note_gone(&rel);
    }
    put("capture: a new node made (RET)", cap, rf_cap);
    put("capture: finished (C-c C-c)", fin, rf_fin);

    // #610: completion at point. The titles made (once per index generation); M-TAB in `[[]]` at a short note's end
    // (corfu's popup on every title); then each character of "harbou" typed and the popup found again at the pause
    // (the key and the tick that follows it)
    let mut made_t = Vec::new();
    for _ in 0..RUNS {
        let t = Instant::now();
        let n = crate::grimacscapf::Names::of_index();
        made_t.push(ms(t));
        assert!(!n.texts.is_empty());
    }
    put("completion: titles made (once per index)", made_t, String::new());
    let (mut cpop, mut cch, mut cworst, mut rf_cpop, mut rf_cch) = (Vec::new(), Vec::new(), Vec::new(), String::new(), String::new());
    {
        let mut a = app_on(&root);
        visit(&mut a, &corpus.short, 0);
        for _ in 0..RUNS {
            let n = cur(&mut a).doc.buf.len();
            cur(&mut a).doc.buf.set_caret(n, false);
            for code in [57, 26, 26, 27, 27] {
                key(&mut a, code, 0);
            }
            key(&mut a, 48, C);
            key(&mut a, 48, C);
            let (t, rf) = timed(&mut a, 15, KEYMOD_ALT);
            assert_ne!(probe(&mut a, "corfu"), "", "the popup");
            cpop.push(t);
            rf_cpop = rf;
            let mut worst = 0.0f64;
            for ch in "harbou".chars() {
                let (k, m) = code_of(ch);
                app_flush(&mut a);
                app_presents_log(true);
                let t = Instant::now();
                grimacs_key(&mut a, &ev_of(k, m));
                a.input_drained = true;
                a.last_input = now_ms();
                crate::grimacs::grimacs_tick(&mut a, now_ms());
                let dt = ms(t);
                a.input_drained = false;
                grimacs_key_up(&mut a, &ev_of(k, m));
                app_flush(&mut a);
                rf_cch = refresh_of(&app_presents_log(false));
                cch.push(dt);
                worst = worst.max(dt);
            }
            assert_ne!(probe(&mut a, "corfu"), "", "the popup narrowed, still open");
            cworst.push(worst);
            key(&mut a, 34, C);
        }
        st(&mut a).bufs.iter_mut().for_each(|b| b.dirty = false);
    }
    put("completion: popup opened (M-TAB, all titles)", cpop, rf_cpop);
    put("completion: a character typed (filter, draw)", cch, rf_cch);
    put("completion: slowest of 6 characters", cworst, String::new());

    // node-find with a two-word query (partial-completion): each character of "harb gard" typed
    let (mut two, mut two_worst, mut rf_two) = (Vec::new(), Vec::new(), String::new());
    {
        let mut a = app_on(&root);
        for _ in 0..RUNS {
            key(&mut a, 46, C);
            key(&mut a, 49, 0);
            key(&mut a, 33, 0);
            let mut worst = 0.0f64;
            for ch in "harb gard".chars() {
                let (k, m) = code_of(ch);
                let (t, rf) = timed(&mut a, k, m);
                two.push(t);
                worst = worst.max(t);
                rf_two = rf;
            }
            two_worst.push(worst);
            key(&mut a, 34, C);
        }
    }
    put("node-find: a character, two-word query", two, rf_two);
    put("node-find: slowest of a two-word query", two_worst, String::new());

    // node-find's rows made with a display template (the manual's: the title to `*`, the tags in gray), on the
    // first C-c n f after the index changed
    let (mut rows_t, mut rf_rows) = (Vec::new(), String::new());
    {
        let mut a = app_on(&root);
        let mut cfg = (*st(&mut a).config).clone();
        cfg.vars.node_template = crate::roamdisplay::node_template(&[("${title:*} ".into(), false), ("${tags:10}".into(), true)]);
        st(&mut a).config = std::rc::Rc::new(cfg);
        for _ in 0..RUNS {
            st(&mut a).node_rows = None;
            key(&mut a, 46, C);
            key(&mut a, 49, 0);
            let (t, rf) = timed(&mut a, 33, 0);
            assert!(probe(&mut a, "mini").starts_with("Node: "));
            rows_t.push(t);
            rf_rows = rf;
            key(&mut a, 34, C);
        }
    }
    put("node-find: opened, display template rows made", rows_t, rf_rows);

    // a save (C-x C-s) of a short note with 20 roam: links to titles (org-roam-link-auto-replace)
    let (mut sv, mut rf_sv) = (Vec::new(), String::new());
    {
        let path = notes.join(&corpus.short);
        let orig = std::fs::read_to_string(&path).unwrap();
        let links: String = (0..20).map(|k| format!(" [[roam:{}]]", corpus.nodes[(k * 37) % corpus.nodes.len()].title)).collect();
        for _ in 0..RUNS {
            let mut a = app_on(&root);
            visit(&mut a, &corpus.short, 0);
            let n = cur(&mut a).doc.buf.len();
            assert!(crate::textview::textdoc_replace(&mut cur(&mut a).doc, n, n, &links, now_ms()));
            crate::grimacs::after(&mut a, crate::textview::Did::Edited);
            app_flush(&mut a);
            key(&mut a, 45, C);
            let (t, rf) = timed(&mut a, 31, C);
            assert_eq!(probe(&mut a, "dirty"), "0");
            assert!(std::fs::read_to_string(&path).unwrap().contains("[[id:"), "made id links");
            sv.push(t);
            rf_sv = rf;
            std::fs::write(&path, &orig).unwrap();
            roam_note_saved(&corpus.short, &orig);
        }
        roam_revalidate();
        pass(1_000_000);
    }
    put("save (C-x C-s) with 20 roam: links", sv, rf_sv);
    // #611: the init file's templates: one (expanded, its capture buffer opened at RET), two (Org's menu at RET)
    let init = root.join("grimacs/init.el");
    std::fs::create_dir_all(root.join("grimacs")).unwrap();
    let owner = "(\"d\" \"default\" plain \"%?\" :target (file+head \"%<%Y%m%d%H%M%S>-${slug}.org\" \"#+title: ${title}\\n#+date: %<%Y-%m-%d>\\n\\n\") :unnarrowed t)";
    let (mut tpl, mut menu, mut rf_tpl, mut rf_menu, mut made) = (Vec::new(), Vec::new(), String::new(), String::new(), Vec::new());
    for (k, two) in (0..RUNS).flat_map(|k| [(k, false), (k, true)]) {
        let second = if two { " (\"r\" \"ref\" plain \"%?\" :target (file+head \"${slug}.org\" \"#+title: ${title}\\n\"))" } else { "" };
        std::fs::write(&init, format!("(setq org-roam-capture-templates '({owner}{second}))\n")).unwrap();
        let mut a = app_on(&root);
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        key(&mut a, 33, 0);
        typ(&mut a, "Qqzt");
        typ(&mut a, &String::from((b'a' + k as u8) as char));
        let (t, rf) = timed(&mut a, RET, 0);
        if two {
            assert_eq!(probe(&mut a, "mini"), "Template key: ");
            menu.push(t);
            rf_menu = rf;
            key(&mut a, 34, C);
        } else {
            assert_eq!(probe(&mut a, "capture"), "1");
            tpl.push(t);
            rf_tpl = rf;
            made.push(probe(&mut a, "file"));
            key(&mut a, 46, C);
            key(&mut a, 37, C);
        }
    }
    let _ = std::fs::remove_file(&init);
    for rel in made {
        let _ = std::fs::remove_file(notes.join(&rel));
        roam_note_gone(&rel);
    }
    put("capture template: expanded, buffer opened", tpl, rf_tpl);
    put("capture template: the menu shown", menu, rf_menu);

    // the dailies: n/5 daily notes more (1,000 at 5,000 nodes), the days before today
    let today = crate::calendar::calendar_today();
    for k in 0..n / 5 {
        let d = crate::calendar::civil_add_days(today, -(k as i64) - 1);
        let ymd = crate::calendar::civil_text(d);
        std::fs::write(notes.join(format!("daily/{ymd}.org")), format!(":PROPERTIES:\n:ID:       DAY-{ymd}\n:END:\n#+title: {ymd}\n* Morning\n")).unwrap();
    }
    roam_revalidate();
    roam_sync_now(u32::MAX);
    let (mut found, mut days) = (Vec::new(), 0);
    for _ in 0..RUNS {
        let t = Instant::now();
        let list = crate::grimacscapture::daily_list("daily", roam_files().into_iter().map(|(r, _)| r));
        let mut v: Vec<_> = list.iter().filter_map(|r| crate::grimacscapture::date_of_name(r)).collect();
        v.sort();
        v.dedup();
        found.push(ms(t));
        days = v.len();
    }
    put("dailies: the days with a note found", found, format!("{days} days"));
    let (mut cal, mut mv, mut rf_cal, mut rf_mv) = (Vec::new(), Vec::new(), String::new(), String::new());
    let mut a = app_on(&root);
    for _ in 0..RUNS {
        key(&mut a, 46, C);
        key(&mut a, 49, 0);
        key(&mut a, 32, 0);
        let (t, rf) = timed(&mut a, 46, 0);
        assert!(probe(&mut a, "mini").starts_with("Find daily-note: "));
        cal.push(t);
        rf_cal = rf;
        let (t, rf) = timed(&mut a, 105, S);
        mv.push(t);
        rf_mv = rf;
        key(&mut a, 34, C);
    }
    put("dailies: calendar opened (C-c n d c)", cal, rf_cal);
    put("dailies: calendar's day moved (S-<left>)", mv, rf_mv);

    (out, corpus)
}

/// An operation's budget on the Kindle (#606), in ms, where it has one.
fn budget_of(name: &str) -> &'static str {
    if name.starts_with("node-find: a character") || name.starts_with("node-find: slowest") || name.starts_with("completion: a character") || name.starts_with("completion: slowest") {
        "5"
    } else if name.starts_with("node-find: opened") || name.starts_with("id link") || name.starts_with("backlinks") {
        "50"
    } else if name.contains("slowest step") || name.contains("slowest load step") {
        "10"
    } else if name.starts_with("save's reindex") {
        "20"
    } else if name.starts_with("long note: a character") {
        "8"
    } else if name.starts_with("dailies: calendar's day") {
        "5"
    } else if name.starts_with("capture template") || name.starts_with("dailies") {
        "50"
    } else {
        ""
    }
}

/// The bench: every operation at 300, 1,000 and 5,000 nodes, printed as a table (this Mac's ms and the Kindle's
/// estimate).
#[test]
#[ignore]
fn roam_bench() {
    assert_eq!(font_init(), 0);
    let sizes = [300usize, 1000, 5000];
    let mut cols = Vec::new();
    for &n in &sizes {
        let (rows, c) = bench_size(n);
        eprintln!(
            "{n} nodes: {} nodes in {} notes ({} long), the most linked has {} backlinks",
            c.nodes.len(),
            c.files.len(),
            c.long.len(),
            c.top_links
        );
        cols.push(rows);
    }
    eprintln!();
    eprint!("| {:<44} |", "operation (ms: Mac / Kindle x20)");
    for n in sizes {
        eprint!(" {:>17} |", format!("{n} nodes"));
    }
    eprintln!(" {:>6} | {:<22} |", "budget", "@5000: refresh, step");
    eprint!("|{}|", "-".repeat(46));
    for _ in sizes {
        eprint!("{}|", "-".repeat(19));
    }
    eprintln!("{}|{}|", "-".repeat(8), "-".repeat(24));
    for (i, (name, _)) in cols[0].iter().enumerate() {
        eprint!("| {name:<44} |");
        for col in &cols {
            let c = &col[i].1;
            eprint!(" {:>7.3} / {:>7.2} |", c.mac, c.mac * KINDLE_X);
        }
        eprintln!(" {:>6} | {:<22} |", budget_of(name), cols[2][i].1.refresh);
    }
}
