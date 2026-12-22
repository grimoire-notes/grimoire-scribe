//! The reading of a recognizer's output (issue #404; the reader in the core, #595): `decode.py` and `lm.py`'s `LM`
//! from tools/hwr, as Rust that gives the reference's readings and scores (tools/hwr/README.md, "Reading").
//!
//! - `Lm`: a language model file (`lm.py` `write`): a character n-gram model in backoff form, stored as a trie of
//!   sorted arrays, and a word list. `Lm::vector` gives the log-probability of each next symbol after a context.
//! - `Reader`: CTC's best path, or a prefix beam search that weighs the language model and the word list against
//!   the network; a word the list does not hold costs a penalty once, and nothing is ever forbidden. A character
//!   written alone, or characters written apart, are read as characters (`Reader::as_chars`), with constants of
//!   their own.
//! - `confidence`: how sure the network is of the characters it names; a line under `DRAWING_FLOOR` is a drawing.
//!
//! The tests read `tools/hwr/fixtures/decode/`: a tiny language model, outputs made by hand and what the reference
//! reads them as.

use std::cell::RefCell;
use std::collections::HashMap;

/// A language model file's first 8 bytes.
pub const LM_MAGIC: &[u8; 8] = b"GRMHLM\x00\x01";
/// Symbols: 0 the edge of a unit (written "\n"), then printable ASCII from the space to the tilde.
pub const V: usize = 96;
/// The log of zero.
const NEG: f64 = -1e30;
/// A character read alone, or characters read apart (`Reader::as_chars`); 0 is as words.
pub const ALONE: u8 = 1;
pub const APART: u8 = 2;
/// Contexts kept before the cache starts again: 768 bytes each, so at most about 6 MB.
const CACHE_MAX: usize = 8192;
/// A line whose characters the network names with less confidence than this is a drawing, a sketch or a scribble,
/// and a page's reading leaves it out (`decode.DRAWING_FLOOR`, which says how it was measured).
pub const DRAWING_FLOOR: f64 = 0.6;

/// A character's symbol: the edge, or its place in the alphabet from 1.
pub fn symbol(ch: char) -> Option<u8> {
    match ch {
        '\n' => Some(0),
        ' '..='~' => Some(ch as u8 - b' ' + 1),
        _ => None,
    }
}

/// The alphabet both files are written in: printable ASCII.
fn ascii_alphabet() -> Vec<char> {
    (' '..='~').collect()
}

/// One level of the trie: the n-grams of one length, each a symbol under its parent, sorted.
struct Level {
    sym: Vec<u8>,
    logp: Vec<f64>,
    /// Below the last level only: each n-gram's backoff weight, and where its children start (one more than
    /// there are n-grams, the last the next level's length).
    bow: Vec<f64>,
    child: Vec<u32>,
}

/// A language model file.
pub struct Lm {
    pub order: usize,
    levels: Vec<Level>,
    /// The word list as the file has it (lowercase, most frequent first, one a line), and where each word is in
    /// it, sorted: a word and a word's beginning are found by bisection, without a set of every prefix.
    text: String,
    sorted: Vec<(u32, u32)>,
    /// The reading's constants the file holds, by name (`lm.DECODE`).
    pub decode: HashMap<String, f64>,
    cache: RefCell<HashMap<Vec<u8>, Box<[f64; V]>>>,
}

/// The constants a language model file may hold (`lm.DECODE`'s keys).
const DECODE_KEYS: [&str; 10] =
    ["beam", "alpha", "beta", "oov", "prune", "chars_frames", "chars_spaced", "chars_alpha", "chars_beta", "chars_spaced_beta"];

/// The most words a language model's list may hold: each costs 8 bytes beside its letters, and the lists made so far
/// hold tens of thousands.
const WORDS_MAX: usize = 1 << 20;
/// The widest beam a language model file may ask for (64 is the usual one).
const BEAM_MAX: f64 = 1024.0;

impl Lm {
    /// Reads a language model file whole, refusing one that is not exactly what its header says (`LM.__init__`).
    pub fn parse(blob: &[u8]) -> Result<Lm, String> {
        if blob.len() < 12 || &blob[..8] != LM_MAGIC {
            return Err("not a language model".into());
        }
        let n = u32::from_le_bytes([blob[8], blob[9], blob[10], blob[11]]) as usize;
        let head_end = 12usize.checked_add(n).filter(|&e| e <= blob.len()).ok_or("the header is cut short")?;
        let head = std::str::from_utf8(&blob[12..head_end]).map_err(|_| "the header is not UTF-8")?;
        let mut kv: HashMap<&str, &str> = HashMap::new();
        for line in head.split('\n').filter(|l| !l.is_empty()) {
            let (k, v) = line.split_once('=').ok_or("a header line without =")?;
            kv.insert(k, v);
        }
        let get = |k: &str| kv.get(k).copied().ok_or_else(|| format!("the header has no {k}"));
        if get("format")? != "1" {
            return Err("a format this reader does not know".into());
        }
        let mut alphabet = Vec::new();
        for v in get("alphabet")?.split(' ') {
            alphabet.push(u32::from_str_radix(v, 16).ok().and_then(char::from_u32).ok_or("an alphabet entry is no character")?);
        }
        if alphabet != ascii_alphabet() {
            return Err("an alphabet this reader does not know".into());
        }
        let order: usize = get("order")?.trim().parse().map_err(|_| "order is not a number")?;
        let scale: f64 = get("scale")?.trim().parse().map_err(|_| "scale is not a number")?;
        let counts: Vec<usize> =
            get("counts")?.split(',').map(|v| v.trim().parse::<usize>()).collect::<Result<_, _>>().map_err(|_| "counts are not numbers")?;
        if order == 0 || order > 16 || counts.len() != order || !(scale > 0.0) {
            return Err("order, counts or scale out of range".into());
        }
        if counts[0] != V {
            return Err("level 1 must hold every symbol".into());
        }
        // (each array is padded to 4 bytes)
        let mut at = head_end;
        let mut take = |size: usize, k: usize| -> Result<&[u8], String> {
            let len = k.checked_mul(size).ok_or("an array's size overflows")?;
            let end = at.checked_add(len).filter(|&e| e <= blob.len()).ok_or("the file is cut short")?;
            let out = &blob[at..end];
            at = at + len.div_ceil(4) * 4;
            Ok(out)
        };
        let i16s = |b: &[u8]| -> Vec<f64> { b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f64 / scale).collect() };
        let mut levels = Vec::with_capacity(order);
        for (lv, &count) in counts.iter().enumerate() {
            let sym = take(1, count)?.to_vec();
            // (a symbol is a place in the arrays of V a context's row is made in)
            if sym.iter().any(|&s| s as usize >= V) {
                return Err("a level holds a symbol past the alphabet".into());
            }
            let logp = i16s(take(2, count)?);
            let (mut bow, mut child) = (Vec::new(), Vec::new());
            if lv + 1 < order {
                bow = i16s(take(2, count)?);
                child = take(4, count + 1)?.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            }
            levels.push(Level { sym, logp, bow, child });
        }
        // (a child run must lie inside the next level, in order: a broken file could otherwise read past it)
        for lv in 0..order.saturating_sub(1) {
            let next = counts[lv + 1] as u32;
            let c = &levels[lv].child;
            if c.windows(2).any(|w| w[0] > w[1]) || c.last().copied().unwrap_or(0) > next {
                return Err("a level's children are out of order".into());
            }
        }
        let size: usize = get("words")?.trim().parse().map_err(|_| "words is not a number")?;
        if at.checked_add(size) != Some(blob.len()) {
            return Err("the size differs from the header's".into());
        }
        let text = std::str::from_utf8(&blob[at..]).ok().filter(|t| t.is_ascii()).ok_or("the word list is not ASCII")?;
        let mut sorted = Vec::new();
        let mut at = 0usize;
        for line in text.split_inclusive('\n').filter(|l| l.ends_with('\n')) {
            if sorted.len() == WORDS_MAX {
                return Err("more words than this reader takes".into());
            }
            sorted.push((at as u32, (line.len() - 1) as u32));
            at += line.len();
        }
        let text = text.to_string();
        sorted.sort_unstable_by(|a, b| text[a.0 as usize..][..a.1 as usize].cmp(&text[b.0 as usize..][..b.1 as usize]));
        let mut decode = HashMap::new();
        for k in DECODE_KEYS {
            if let Ok(v) = get(k) {
                let v = v.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("{k} is not a number"))?;
                if k == "beam" && !(1.0..=BEAM_MAX).contains(&v) {
                    return Err("beam is out of range".into());
                }
                decode.insert(k.to_string(), v);
            }
        }
        Ok(Lm { order, levels, text, sorted, decode, cache: RefCell::new(HashMap::new()) })
    }

    /// How many words the list holds.
    pub fn word_count(&self) -> usize {
        self.sorted.len()
    }

    fn word(&self, i: usize) -> &str {
        let (a, n) = self.sorted[i];
        &self.text[a as usize..][..n as usize]
    }

    /// The first word in sorted order that is not before `s`.
    fn lower_bound(&self, s: &str) -> usize {
        self.sorted.partition_point(|&(a, n)| &self.text[a as usize..][..n as usize] < s)
    }

    /// Whether `s` is a listed word.
    pub fn is_word(&self, s: &str) -> bool {
        let i = self.lower_bound(s);
        i < self.sorted.len() && self.word(i) == s
    }

    /// Whether a listed word begins with `s`: the words that do stand together in sorted order, from the first
    /// that is not before `s`.
    pub fn is_prefix(&self, s: &str) -> bool {
        let i = self.lower_bound(s);
        i < self.sorted.len() && self.word(i).starts_with(s)
    }

    /// The index of the stored n-gram `ctx` (symbols) at its level, if it is stored. Level 1 holds all 96 symbols
    /// in order; a node's children are a sorted run in the next level.
    fn node(&self, ctx: &[u8]) -> Option<usize> {
        let mut i = ctx[0] as usize;
        for lv in 1..ctx.len() {
            let child = &self.levels[lv - 1].child;
            let (a, b) = (child[i] as usize, child[i + 1] as usize);
            match self.levels[lv].sym[a..b].binary_search(&ctx[lv]) {
                Ok(j) => i = a + j,
                Err(_) => return None,
            }
        }
        Some(i)
    }

    /// The log-probabilities of the 96 symbols after `ctx` (symbols; only the last order - 1 count), index 0 the
    /// unit's end. A stored n-gram gives its own value; any other symbol the context's backoff weight plus its value
    /// after the context's suffix.
    pub fn vector(&self, ctx: &[u8]) -> [f64; V] {
        let ctx = if ctx.len() >= self.order { &ctx[ctx.len() + 1 - self.order..] } else { ctx };
        if let Some(v) = self.cache.borrow().get(ctx) {
            return **v;
        }
        let v = if ctx.is_empty() {
            let mut v = [0.0; V];
            v.copy_from_slice(&self.levels[0].logp);
            v
        } else {
            let mut v = self.vector(&ctx[1..]);
            if let Some(i) = self.node(ctx) {
                let lvl = &self.levels[ctx.len() - 1];
                let bow = lvl.bow[i];
                for x in v.iter_mut() {
                    *x += bow;
                }
                let (a, b) = (lvl.child[i] as usize, lvl.child[i + 1] as usize);
                let next = &self.levels[ctx.len()];
                for k in a..b {
                    v[next.sym[k] as usize] = next.logp[k];
                }
            }
            v
        };
        let mut cache = self.cache.borrow_mut();
        if cache.len() > CACHE_MAX {
            cache.clear();
        }
        cache.insert(ctx.to_vec(), Box::new(v));
        v
    }

    /// The symbols of a string: the edge and printable ASCII; anything else is not in the model.
    pub fn symbols(s: &str) -> Option<Vec<u8>> {
        s.chars().map(symbol).collect()
    }
}

/// log(exp(a) + exp(b)).
fn add(a: f64, b: f64) -> f64 {
    let (a, b) = if a < b { (b, a) } else { (a, b) };
    if b <= NEG {
        return a;
    }
    a + (b - a).exp().ln_1p()
}

/// The most likely output of a frame, the first of equals (numpy's `argmax`).
fn argmax(row: &[f64]) -> usize {
    let mut best = 0;
    for (i, &v) in row.iter().enumerate() {
        if v > row[best] {
            best = i;
        }
    }
    best
}

/// How sure the network is of the characters it names: the mean probability of the likeliest output over the frames
/// where that output is not the blank, 0 when it is the blank in every frame (`decode.confidence`). `logp` is frames
/// rows of `n_out` outputs.
pub fn confidence(logp: &[f64], n_out: usize) -> f64 {
    let (mut sum, mut named) = (0.0, 0usize);
    for row in logp.chunks_exact(n_out) {
        let v = argmax(row);
        if v != 0 {
            sum += row[v].exp();
            named += 1;
        }
    }
    if named == 0 {
        0.0
    } else {
        sum / named as f64
    }
}

/// A prefix the search holds: the log-probabilities of the network's paths that give it ending in a blank and in
/// its last character, what else it has earned (language model, beta, penalties), and the word being read.
#[derive(Clone)]
struct Entry {
    pb: f64,
    pc: f64,
    prior: f64,
    run: String,
    /// 0 its letters so far begin a listed word; 1 they do not, and the penalty was taken; 2 it began right after a
    /// digit (1st, 3pm, 5kg), and the list does not judge it.
    state: u8,
}

/// The prefixes of one frame, in the order they were first reached (which settles ties, as the reference's dict
/// and `heapq.nlargest` do).
#[derive(Default)]
struct Beams {
    list: Vec<(String, Entry)>,
    at: HashMap<String, usize>,
}

impl Beams {
    fn index(&mut self, p: &str, make: impl FnOnce() -> Entry) -> usize {
        if let Some(&i) = self.at.get(p) {
            return i;
        }
        self.list.push((p.to_string(), make()));
        self.at.insert(p.to_string(), self.list.len() - 1);
        self.list.len() - 1
    }
}

/// How a unit is read: the constants and what they weigh (`decode.Reader`).
pub struct Reader<'a> {
    lm: Option<&'a Lm>,
    alphabet: Vec<char>,
    pub beam: usize,
    pub prune: f64,
    pub alpha: f64,
    pub beta: f64,
    pub oov: f64,
    pub chars_frames: usize,
    pub chars_spaced: bool,
    /// alpha, beta and oov for a unit read as a character alone, and as characters apart.
    chars_weights: [(f64, f64, f64); 2],
}

impl<'a> Reader<'a> {
    /// A reader with the constants the language model file holds (`decode.reader_for`), the reference's defaults
    /// for any it does not. `alphabet` is the network's, outputs 1 and up; with a language model it must be the
    /// model's.
    pub fn new(lm: Option<&'a Lm>, alphabet: &[char]) -> Result<Reader<'a>, String> {
        if lm.is_some() && alphabet != ascii_alphabet().as_slice() {
            return Err("the network's alphabet is not the language model's".into());
        }
        let c = |k: &str, d: f64| lm.and_then(|m| m.decode.get(k).copied()).unwrap_or(d);
        let on = lm.is_some();
        let (alpha, beta, oov) = if on { (c("alpha", 0.7), c("beta", 2.5), c("oov", 3.0)) } else { (0.0, 0.0, 0.0) };
        let (ca, cb, csb) = (c("chars_alpha", 0.0), c("chars_beta", -2.0), c("chars_spaced_beta", -2.0));
        let none = (0.0, 0.0, 0.0);
        Ok(Reader {
            lm,
            alphabet: alphabet.to_vec(),
            beam: c("beam", 64.0) as usize,
            prune: c("prune", 0.0001),
            alpha,
            beta,
            oov,
            chars_frames: c("chars_frames", 14.0) as usize,
            chars_spaced: c("chars_spaced", 1.0) != 0.0,
            chars_weights: if on { [(ca, cb, 0.0), (ca, csb, 0.0)] } else { [none, none] },
        })
    }

    /// The text the most likely output of each frame spells: repeats merged, blanks left out. `logp` is frames rows
    /// of the network's outputs.
    pub fn best_path(&self, logp: &[f64]) -> String {
        let n_out = self.alphabet.len() + 1;
        let mut out = String::new();
        let mut prev = 0;
        for row in logp.chunks_exact(n_out) {
            let v = argmax(row);
            if v != prev && v != 0 {
                out.push(self.alphabet[v - 1]);
            }
            prev = v;
        }
        out
    }

    /// The reading of a unit: the best path when there is neither a language model nor a beam, else the search.
    pub fn read(&self, logp: &[f64]) -> String {
        if self.beam <= 1 && self.lm.is_none() {
            return self.best_path(logp);
        }
        self.search(logp, self.as_chars(logp)).0
    }

    /// How a unit is read: APART when chars_spaced is on and its best path is two or more characters each alone
    /// between single spaces; ALONE when it has at most chars_frames frames, or its best path is one character;
    /// else 0, as words. Only with a language model; without one the readings are the same.
    pub fn as_chars(&self, logp: &[f64]) -> u8 {
        if self.lm.is_none() {
            return 0;
        }
        let b = if self.chars_spaced { self.best_path(logp) } else { String::new() };
        if !b.is_empty() && b.split(' ').all(|w| w.chars().count() == 1) {
            return if b.chars().count() > 1 { APART } else { ALONE };
        }
        let frames = logp.len() / (self.alphabet.len() + 1);
        if self.chars_frames > 0 && frames <= self.chars_frames {
            return ALONE;
        }
        0
    }

    /// The cost of reading the letter ch after prefix, and the word's new run and state.
    fn letter(&self, prefix: &str, run: &str, state: u8, ch: char, oov: f64) -> (f64, String, u8) {
        let state = if run.is_empty() {
            if prefix.chars().last().is_some_and(|c| c.is_ascii_digit()) { 2 } else { 0 }
        } else {
            state
        };
        let mut run = run.to_string();
        run.push(ch.to_ascii_lowercase());
        if state == 0 && oov != 0.0 && self.lm.is_some_and(|m| !m.is_prefix(&run)) {
            return (-oov, run, 1);
        }
        (0.0, run, state)
    }

    /// The cost of ending a word: the penalty, if its letters began a listed word but are not one.
    fn close(&self, run: &str, state: u8, oov: f64) -> f64 {
        if state == 0 && run.len() >= 2 && oov != 0.0 && self.lm.is_some_and(|m| !m.is_word(run)) {
            return -oov;
        }
        0.0
    }

    /// alpha times the language model's log-probability of symbol c (0: the end) after prefix.
    fn lm_cost(&self, prefix: &str, c: u8, alpha: f64) -> f64 {
        let Some(m) = self.lm else { return 0.0 };
        if alpha == 0.0 {
            return 0.0;
        }
        // ("\n" is the unit's start; only the last order - 1 symbols count)
        let mut ctx: Vec<u8> = Vec::with_capacity(m.order);
        let keep = m.order - 1;
        let tail: Vec<u8> = prefix.chars().rev().take(keep).filter_map(symbol).collect();
        if tail.len() < keep {
            ctx.push(0);
        }
        ctx.extend(tail.iter().rev());
        alpha * m.vector(&ctx)[c as usize]
    }

    /// The beam search: the reading and its score. chars: 0 as words; ALONE or APART as characters, with their
    /// constants and no word-list penalty.
    pub fn search(&self, logp: &[f64], chars: u8) -> (String, f64) {
        let n_out = self.alphabet.len() + 1;
        let (alpha, beta, oov) = if chars > 0 { self.chars_weights[(chars - 1) as usize] } else { (self.alpha, self.beta, self.oov) };
        let floor = self.prune.ln();
        let mut beams = Beams::default();
        beams.index("", || Entry { pb: 0.0, pc: NEG, prior: 0.0, run: String::new(), state: 0 });
        for y in logp.chunks_exact(n_out) {
            let tried: Vec<usize> = (1..n_out).filter(|&c| y[c] >= floor).collect();
            let mut nxt = Beams::default();
            for (p, e0) in &beams.list {
                let total = add(e0.pb, e0.pc);
                let i = nxt.index(p, || Entry { pb: NEG, pc: NEG, prior: e0.prior, run: e0.run.clone(), state: e0.state });
                nxt.list[i].1.pb = add(nxt.list[i].1.pb, total + y[0]);
                let last_ch = p.chars().last();
                if let Some(lc) = last_ch {
                    let last = self.alphabet.iter().position(|&a| a == lc).map_or(0, |k| k + 1);
                    nxt.list[i].1.pc = add(nxt.list[i].1.pc, e0.pc + y[last]);
                }
                for &c in &tried {
                    let ch = self.alphabet[c - 1];
                    let mut q = p.clone();
                    q.push(ch);
                    let j = nxt.index(&q, || {
                        let (cost, run2, state2) = if ch.is_ascii_alphabetic() {
                            self.letter(p, &e0.run, e0.state, ch, oov)
                        } else {
                            (self.close(&e0.run, e0.state, oov), String::new(), 0)
                        };
                        let sym = symbol(ch).unwrap_or(0);
                        Entry { pb: NEG, pc: NEG, prior: e0.prior + self.lm_cost(p, sym, alpha) + beta + cost, run: run2, state: state2 }
                    });
                    // (the same character twice needs a blank between: only the paths ending in a blank)
                    let from = if last_ch == Some(ch) { e0.pb } else { total };
                    nxt.list[j].1.pc = add(nxt.list[j].1.pc, from + y[c]);
                }
            }
            // The best `beam`, the earlier of equals first.
            let score = |e: &Entry| add(e.pb, e.pc) + e.prior;
            let mut order: Vec<usize> = (0..nxt.list.len()).collect();
            order.sort_by(|&a, &b| score(&nxt.list[b].1).partial_cmp(&score(&nxt.list[a].1)).unwrap_or(std::cmp::Ordering::Equal));
            order.truncate(self.beam);
            let mut kept = Beams::default();
            let mut taken: Vec<Option<(String, Entry)>> = nxt.list.into_iter().map(Some).collect();
            for k in order {
                let (p, e) = taken[k].take().unwrap();
                kept.index(&p, || e);
            }
            beams = kept;
        }
        let (mut best, mut out) = (NEG, String::new());
        for (p, e) in &beams.list {
            let s = add(e.pb, e.pc) + e.prior + self.close(&e.run, e.state, oov) + self.lm_cost(p, 0, alpha);
            if s > best {
                best = s;
                out = p.clone();
            }
        }
        (out, best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json_min::{json_get, json_parse, json_string, JsonTok, JsonType};

    const LM_BIN: &[u8] = include_bytes!("../../tools/hwr/fixtures/decode/lm.bin");
    const EXPECTED: &str = include_str!("../../tools/hwr/fixtures/decode/expected.json");

    struct Doc {
        text: &'static [u8],
        toks: Vec<JsonTok>,
    }

    impl Doc {
        fn new(text: &'static str) -> Doc {
            let text = text.as_bytes();
            let mut toks = vec![JsonTok::default(); 100_000];
            let n = json_parse(text, &mut toks);
            assert!(n > 0, "the fixture reads as JSON");
            toks.truncate(n as usize);
            Doc { text, toks }
        }
        fn get(&self, obj: i32, key: &str) -> i32 {
            let v = json_get(self.text, &self.toks, obj, key);
            assert!(v >= 0, "the fixture has {key}");
            v
        }
        fn items(&self, arr: i32) -> Vec<i32> {
            let t = &self.toks[arr as usize];
            assert_eq!(t.type_, JsonType::Array);
            let mut out = Vec::new();
            let mut at = arr + 1;
            for _ in 0..t.size {
                out.push(at);
                at = self.toks[at as usize].next;
            }
            out
        }
        fn num(&self, tok: i32) -> f64 {
            let t = &self.toks[tok as usize];
            std::str::from_utf8(&self.text[t.start as usize..t.end as usize]).unwrap().parse().unwrap()
        }
        fn string(&self, tok: i32) -> String {
            let mut out = Vec::new();
            assert!(json_string(self.text, &self.toks[tok as usize], &mut out, 1 << 16));
            String::from_utf8(out).unwrap()
        }
    }

    #[test]
    fn the_fixtures_language_model_gives_the_references_values() {
        let lm = Lm::parse(LM_BIN).expect("the fixture's language model reads");
        assert_eq!(lm.order, 3);
        assert_eq!(lm.word_count(), 25);
        let d = Doc::new(EXPECTED);
        let consts = d.get(0, "constants");
        for k in DECODE_KEYS {
            assert_eq!(lm.decode[k], d.num(d.get(consts, k)), "{k}");
        }
        for c in d.items(d.get(0, "contexts")) {
            let ctx = d.string(d.get(c, "context"));
            let v = lm.vector(&Lm::symbols(&ctx).unwrap());
            let want = d.items(d.get(c, "logp"));
            assert_eq!(want.len(), V);
            for (s, &w) in want.iter().enumerate() {
                assert!((v[s] - d.num(w)).abs() <= 0.5e-4 + 1e-9, "after {ctx:?}, symbol {s}: {} against {}", v[s], d.num(w));
            }
        }
    }

    #[test]
    fn the_fixtures_units_read_as_the_reference_reads_them() {
        let lm = Lm::parse(LM_BIN).unwrap();
        let alphabet = ascii_alphabet();
        let rd = Reader::new(Some(&lm), &alphabet).unwrap();
        assert_eq!((rd.beam, rd.chars_frames), (64, 3));
        let d = Doc::new(EXPECTED);
        let units = d.items(d.get(0, "units"));
        assert_eq!(units.len(), 8);
        for (ui, &u) in units.iter().enumerate() {
            let mut logp = Vec::new();
            for f in d.items(d.get(u, "frames")) {
                let parts = d.items(f);
                let mut row = vec![d.num(parts[0]); V];
                for kv in d.items(parts[1]) {
                    let kv = d.items(kv);
                    row[d.num(kv[0]) as usize] = d.num(kv[1]);
                }
                logp.extend(row);
            }
            assert_eq!(rd.best_path(&logp), d.string(d.get(u, "best_path")), "unit {ui}: best path");
            let chars = rd.as_chars(&logp);
            assert_eq!(chars as f64, d.num(d.get(u, "chars")), "unit {ui}: read as");
            let (got, score) = rd.search(&logp, chars);
            assert_eq!(got, d.string(d.get(u, "beam")), "unit {ui}: reading");
            let want = d.num(d.get(u, "score"));
            assert!((score - want).abs() <= 0.5e-4 + 1e-9, "unit {ui}: score {score} against {want}");
            assert_eq!(rd.read(&logp), got);
            let (sure, want) = (confidence(&logp, V), d.num(d.get(u, "confidence")));
            assert!((sure - want).abs() <= 0.5e-6 + 1e-9, "unit {ui}: confidence {sure} against {want}");
        }
        assert_eq!(DRAWING_FLOOR, d.num(d.get(0, "floor")), "the reference's floor");
    }

    /// decode.py's own test (TestConfidence), and a line a little either side of the floor.
    #[test]
    fn only_the_frames_that_name_a_character_say_how_sure_the_network_is() {
        // (a frame for each (output, its probability), the rest shared evenly)
        let logp = |frames: &[(usize, f64)]| -> Vec<f64> {
            let mut out = Vec::new();
            for &(v, p) in frames {
                let mut row = vec![((1.0 - p) / (V - 1) as f64).ln(); V];
                row[v] = p.ln();
                out.extend(row);
            }
            out
        };
        let sure = |frames: &[(usize, f64)]| confidence(&logp(frames), V);
        assert!((sure(&[(0, 0.99), (34, 0.97), (0, 0.99), (35, 0.95), (0, 0.6)]) - 0.96).abs() < 1e-9, "the blanks do not count");
        assert!((sure(&[(0, 0.99), (17, 0.4), (0, 0.99), (50, 0.5)]) - 0.45).abs() < 1e-9);
        assert_eq!(sure(&[(0, 0.9); 5]), 0.0, "nothing named");
        assert_eq!(sure(&[]), 0.0);
        assert!(sure(&[(3, 0.7), (0, 0.9), (9, 0.501)]) >= DRAWING_FLOOR);
        assert!(sure(&[(3, 0.7), (0, 0.9), (9, 0.499)]) < DRAWING_FLOOR);
        // (as likely as the blank is not named: the first of equals, as the reference has it)
        assert_eq!(confidence(&vec![(1.0 / V as f64).ln(); V], V), 0.0);
    }

    #[test]
    fn without_a_language_model_the_reading_is_the_networks() {
        let alphabet = ascii_alphabet();
        let rd = Reader::new(None, &alphabet).unwrap();
        // (two frames: "a" then a blank)
        let mut logp = vec![-9.0; 2 * V];
        logp[symbol('a').unwrap() as usize] = -0.01;
        logp[V] = -0.01;
        assert_eq!(rd.as_chars(&logp), 0);
        assert_eq!(rd.read(&logp), "a");
        assert_eq!(rd.search(&logp, 0).0, "a");
    }

    /// The fixture's language model with a constant of its header set to `v`.
    fn with_constant(key: &str, v: &str) -> Vec<u8> {
        let end = 12 + u32::from_le_bytes([LM_BIN[8], LM_BIN[9], LM_BIN[10], LM_BIN[11]]) as usize;
        let head = std::str::from_utf8(&LM_BIN[12..end]).unwrap();
        let mut lines: Vec<String> = head.split('\n').filter(|l| !l.is_empty() && !l.starts_with(&format!("{key}="))).map(str::to_string).collect();
        lines.push(format!("{key}={v}"));
        let head = lines.join("\n") + "\n";
        [&LM_BIN[..8], &(head.len() as u32).to_le_bytes(), head.as_bytes(), &LM_BIN[end..]].concat()
    }

    #[test]
    fn a_broken_language_model_is_refused() {
        assert!(Lm::parse(b"").is_err());
        assert!(Lm::parse(&LM_BIN[..LM_BIN.len() - 1]).is_err(), "a byte short");
        let mut long = LM_BIN.to_vec();
        long.push(b'x');
        assert!(Lm::parse(&long).is_err(), "a byte over");
        let mut bad = LM_BIN.to_vec();
        bad[3] = b'X';
        assert!(Lm::parse(&bad).is_err(), "another magic");
        // A symbol past the alphabet: read, it would end the run at every page. (Level 1's symbols come first after
        // the header.)
        let head = 12 + u32::from_le_bytes([LM_BIN[8], LM_BIN[9], LM_BIN[10], LM_BIN[11]]) as usize;
        for (sym, reads) in [(LM_BIN[head], true), (V as u8 - 1, true), (V as u8, false), (200, false)] {
            let mut bad = LM_BIN.to_vec();
            bad[head] = sym;
            assert_eq!(Lm::parse(&bad).is_ok(), reads, "symbol {sym}");
        }
        // Constants no search can run with.
        for (key, values) in [("beam", ["0", "1e18", "nan"]), ("alpha", ["inf", "nan", "x"])] {
            for v in values {
                assert!(Lm::parse(&with_constant(key, v)).is_err(), "{key}={v}");
            }
        }
        assert_eq!(Lm::parse(&with_constant("beam", "32")).unwrap().decode["beam"], 32.0);
        let lm = Lm::parse(LM_BIN).unwrap();
        let other: Vec<char> = ('a'..='z').collect();
        assert!(Reader::new(Some(&lm), &other).is_err(), "a network of another alphabet");
    }
}
