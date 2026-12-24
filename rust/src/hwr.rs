//! Handwriting to text (issue #404; this part, the reader in the core, #595): the recognizer tools/hwr trains, run
//! here. The Python there is the reference, and this file gives its numbers (tools/hwr/README.md has the reasons,
//! the feature spec and the model file):
//!
//! - `frame` and `features`: feature spec 1 (`features.py`), a unit of ink (a line, or a part of one) to rows of
//!   four numbers, one per point resampled along the strokes.
//! - `Model`: a recognizer's `model.bin` (`export.py` `read_model`), read whole and checked, at 32-bit or 16-bit
//!   weights; `Model::run`, its network (`export.py` `run`): a strided convolution, bidirectional LSTM layers and an
//!   output layer, giving natural-log probabilities for each frame, output 0 being CTC's blank.
//! - `best_path`: the text the most likely output of each frame spells.
//!
//! The tests read `tools/hwr/fixtures/tiny/`: a model of random weights, three units of ink and what the reference
//! gives for them.

use std::collections::HashMap;

/// The feature spec this file implements; a model trained on another is refused.
pub const SPEC_VERSION: u32 = 1;
/// Numbers per feature row: dx, dy, up, yr.
pub const N_FEATURES: usize = 4;
/// The resampling step, in units of the scale s.
pub const STEP: f64 = 0.125;
const JUMP_MAX: f64 = 4.0;
const YR_MAX: f64 = 3.0;
/// A unit this many times wider than tall starts to have its slope removed, and this wide all of it.
const SKEW_FROM: f64 = 3.0;
const SKEW_FULL: f64 = 8.0;
const SKEW_MAX: f64 = 0.3;

/// A point of ink: x, y in page pixels, y down.
pub type Pt = [f64; 2];

/// A unit's frame: its middle line y = a + b x and its scale s; a point's height over the line is in units of s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub a: f64,
    pub b: f64,
    pub s: f64,
}

/// The value under which the share q of the weight lies, v sorted by the caller (`_wquantile`: the sums run in
/// order, and the first at or over q of the whole is taken, as numpy's `searchsorted` does on the left).
fn wquantile(v: &[f64], w: &[f64], q: f64) -> f64 {
    let mut c = Vec::with_capacity(w.len());
    let mut acc = 0.0;
    for &x in w {
        acc += x;
        c.push(acc);
    }
    let target = q * acc;
    let i = c.iter().position(|&x| x >= target).unwrap_or(c.len());
    v[i.min(v.len() - 1)]
}

/// The frame of a unit of strokes (at least one point among them).
pub fn frame(strokes: &[&[Pt]]) -> Frame {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let (mut ysum, mut n) = (0.0, 0usize);
    for s in strokes {
        for p in s.iter() {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
            ysum += p[1];
            n += 1;
        }
    }
    let (w, h) = (x1 - x0, y1 - y0);
    // Every pen-down segment: its midpoint and its length.
    let (mut mx, mut my, mut ln) = (Vec::new(), Vec::new(), Vec::new());
    for s in strokes {
        for k in 1..s.len() {
            let (dx, dy) = (s[k][0] - s[k - 1][0], s[k][1] - s[k - 1][1]);
            ln.push((dx * dx + dy * dy).sqrt());
            mx.push((s[k][0] + s[k - 1][0]) * 0.5);
            my.push((s[k][1] + s[k - 1][1]) * 0.5);
        }
    }
    let total: f64 = ln.iter().sum();
    if total <= 0.0 {
        // (dots only: no length to measure; the middle is the mean, the scale the larger side)
        return Frame { a: ysum / n.max(1) as f64, b: 0.0, s: w.max(h).max(1.0) };
    }
    // The slope of the line of writing, by length; it counts only as the unit gets wide ("fly" leans by its letters,
    // not by its line).
    let mut b = 0.0;
    if h > 0.0 && w > SKEW_FROM * h {
        let cx = mx.iter().zip(&ln).map(|(x, l)| x * l).sum::<f64>() / total;
        let cy = my.iter().zip(&ln).map(|(y, l)| y * l).sum::<f64>() / total;
        let var: f64 = mx.iter().zip(&ln).map(|(x, l)| l * ((x - cx) * (x - cx))).sum();
        if var > 0.0 {
            let cov: f64 = mx.iter().zip(&my).zip(&ln).map(|((x, y), l)| l * (x - cx) * (y - cy)).sum();
            b = (cov / var).clamp(-SKEW_MAX, SKEW_MAX);
            b *= ((w / h - SKEW_FROM) / (SKEW_FULL - SKEW_FROM)).min(1.0);
        }
    }
    // The middle: the median height over that slope, by length; the scale: the spread from the 10th to the 90th
    // percentile, a little over the x-height for a line of mixed letters.
    let mut r: Vec<(f64, f64)> = my.iter().zip(&mx).zip(&ln).map(|((y, x), l)| (y - b * x, *l)).collect();
    r.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
    let (rv, lw): (Vec<f64>, Vec<f64>) = r.into_iter().unzip();
    let a = wquantile(&rv, &lw, 0.5);
    let s = wquantile(&rv, &lw, 0.9) - wquantile(&rv, &lw, 0.1);
    Frame { a, b, s: s.max(0.25 * h).max(1.0) }
}

/// numpy's `interp` at t over the cumulative lengths c (never decreasing): the last j with c[j] <= t, its point
/// when t is c[j] or past the end, else the straight line to the next.
fn interp(t: f64, c: &[f64], p: &[Pt], d: usize) -> f64 {
    let n = c.len();
    if t < c[0] {
        return p[0][d];
    }
    if t > c[n - 1] {
        return p[n - 1][d];
    }
    let j = c.partition_point(|&v| v <= t) - 1;
    if j == n - 1 || c[j] == t {
        return p[j][d];
    }
    let slope = (p[j + 1][d] - p[j][d]) / (c[j + 1] - c[j]);
    slope * (t - c[j]) + p[j][d]
}

/// Points along a stroke at 0, step, 2 step... of its length, and its last point when more than half a step is
/// left over; a stroke of one point is that point (`_resample`).
fn resample(s: &[Pt], step: f64) -> Vec<Pt> {
    if s.len() < 2 {
        return s[..1].to_vec();
    }
    let mut c = Vec::with_capacity(s.len());
    c.push(0.0);
    let mut acc = 0.0;
    for k in 1..s.len() {
        let (dx, dy) = (s[k][0] - s[k - 1][0], s[k][1] - s[k - 1][1]);
        acc += (dx * dx + dy * dy).sqrt();
        c.push(acc);
    }
    let k = (acc / step) as usize;
    let mut out = Vec::with_capacity(k + 2);
    for i in 0..=k {
        let t = i as f64 * step;
        out.push([interp(t, &c, s, 0), interp(t, &c, s, 1)]);
    }
    if acc - k as f64 * step > 0.5 * step {
        out.push(s[s.len() - 1]);
    }
    out
}

/// The feature rows of a unit of ink: its strokes in reading order by word, in writing order inside a word. `scale`
/// replaces the unit's own s when the caller has measured the whole line (a word cut out of it).
pub fn features(strokes: &[&[Pt]], scale: Option<f64>) -> Vec<[f32; N_FEATURES]> {
    let strokes: Vec<&[Pt]> = strokes.iter().copied().filter(|s| !s.is_empty()).collect();
    if strokes.is_empty() {
        return Vec::new();
    }
    let f = frame(&strokes);
    let s = match scale {
        Some(v) if v > 0.0 => v,
        _ => f.s,
    };
    let step = STEP * s;
    let mut rows = Vec::new();
    let mut prev: Option<Pt> = None;
    let mut st: Vec<Pt> = Vec::new();
    for stroke in strokes {
        st.clear();
        st.extend(stroke.iter().map(|p| [p[0], p[1] - (f.a + f.b * p[0])]));
        let pts = resample(&st, step);
        for (k, p) in pts.iter().enumerate() {
            let mut r = [0.0f64; N_FEATURES];
            if k == 0 {
                // (the pen came here in the air: the jump from the last stroke's end, in units of s)
                if let Some(q) = prev {
                    r[0] = ((p[0] - q[0]) / s).clamp(-JUMP_MAX, JUMP_MAX);
                    r[1] = ((p[1] - q[1]) / s).clamp(-JUMP_MAX, JUMP_MAX);
                }
                r[2] = 1.0;
            } else {
                r[0] = (p[0] - pts[k - 1][0]) / step;
                r[1] = (p[1] - pts[k - 1][1]) / step;
            }
            r[3] = (p[1] / s).clamp(-YR_MAX, YR_MAX);
            rows.push([r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32]);
        }
        prev = Some(pts[pts.len() - 1]);
    }
    rows
}

/// The file's first 8 bytes.
pub const MAGIC: &[u8; 8] = b"GRMHWR\x00\x01";
/// The most of any size a model may give: refused past it before anything is held for it.
const DIM_MAX: usize = 1 << 14;
const LAYERS_MAX: usize = 16;

/// One direction of one LSTM layer: the gates' weights in the order i, f, g, o.
struct Lstm {
    n_in: usize,
    /// [4 hidden][n_in]
    w_ih: Vec<f32>,
    /// [4 hidden][hidden]
    w_hh: Vec<f32>,
    /// [4 hidden]: the training framework's two biases, added
    b: Vec<f32>,
}

/// A recognizer's network, its alphabet and its word list, as `model.bin` holds them.
pub struct Model {
    pub conv: usize,
    pub kernel: usize,
    pub stride: usize,
    pub hidden: usize,
    pub layers: usize,
    /// Outputs: CTC's blank, then one per character of the alphabet.
    pub n_out: usize,
    pub alphabet: Vec<char>,
    /// The word list, most frequent first.
    pub lexicon: String,
    /// The language model file the model carries after its word list (hwrread::Lm::parse reads it), empty for none.
    pub lm: Vec<u8>,
    /// [conv][kernel][N_FEATURES]
    conv_w: Vec<f32>,
    conv_b: Vec<f32>,
    /// Layer by layer, forward then backward.
    lstm: Vec<Lstm>,
    /// [n_out][2 hidden]
    out_w: Vec<f32>,
    out_b: Vec<f32>,
}

/// A 16-bit float's value.
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    let bits = if exp == 0 {
        if man == 0 {
            sign
        } else {
            // (a subnormal: shifted up until its leading bit is the implicit one)
            let (mut e, mut m) = (113u32, man);
            while m & 0x400 == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x3ff) << 13)
        }
    } else if exp == 31 {
        sign | 0x7f80_0000 | (man << 13)
    } else {
        sign | ((exp + 127 - 15) << 23) | (man << 13)
    };
    f32::from_bits(bits)
}

/// The weights of a file read in order.
struct Weights<'a> {
    blob: &'a [u8],
    at: usize,
    half: bool,
}

impl Weights<'_> {
    fn take(&mut self, n: usize) -> Vec<f32> {
        let size = if self.half { 2 } else { 4 };
        let b = &self.blob[self.at..self.at + n * size];
        self.at += n * size;
        if self.half {
            b.chunks_exact(2).map(|c| f16_to_f32(u16::from_le_bytes([c[0], c[1]]))).collect()
        } else {
            b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
        }
    }
}

/// How many weights a model of these sizes has. In 64 bits: sizes within their limits (DIM_MAX) make more than 32
/// hold, and a count that wrapped on the Kindle passed for a small file's.
fn weight_count(conv: usize, kernel: usize, hidden: usize, layers: usize, n_out: usize) -> u64 {
    let (conv, kernel, hidden, n_out) = (conv as u64, kernel as u64, hidden as u64, n_out as u64);
    let mut count = conv * kernel * N_FEATURES as u64 + conv;
    for layer in 0..layers {
        let n_in = if layer == 0 { conv } else { 2 * hidden };
        count += 2 * (4 * hidden * n_in + 4 * hidden * hidden + 4 * hidden);
    }
    count + n_out * 2 * hidden + n_out
}

impl Model {
    /// Reads a `model.bin` whole, refusing a file that is not exactly what its header says (`read_model`).
    pub fn parse(blob: &[u8]) -> Result<Model, String> {
        if blob.len() < 12 || &blob[..8] != MAGIC {
            return Err("not a recognizer model".into());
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
        if get("format")? != "1" || get("features")? != SPEC_VERSION.to_string() {
            return Err("a format or feature spec this reader does not know".into());
        }
        let num = |k: &str| -> Result<usize, String> {
            let v: usize = get(k)?.trim().parse().map_err(|_| format!("{k} is not a number"))?;
            if v == 0 || v > DIM_MAX {
                return Err(format!("{k} is out of range"));
            }
            Ok(v)
        };
        let (nf, conv, kernel, stride) = (num("n_features")?, num("conv")?, num("kernel")?, num("stride")?);
        let (hidden, layers, n_out) = (num("hidden")?, num("layers")?, num("n_out")?);
        if nf != N_FEATURES {
            return Err("the model reads other features than spec 1's".into());
        }
        if layers > LAYERS_MAX || n_out < 2 {
            return Err("layers or outputs out of range".into());
        }
        let mut alphabet = Vec::new();
        for v in get("alphabet")?.split(' ') {
            let c = u32::from_str_radix(v, 16).ok().and_then(char::from_u32).ok_or("an alphabet entry is no character")?;
            alphabet.push(c);
        }
        if alphabet.len() != n_out - 1 {
            return Err("alphabet and outputs differ".into());
        }
        let half = match get("dtype")? {
            "f32" => false,
            "f16" => true,
            _ => return Err("a dtype this reader does not know".into()),
        };
        let lex: usize = get("lexicon")?.trim().parse().map_err(|_| "lexicon is not a number")?;
        let lm_len: usize = match kv.get("lm") {
            Some(v) => v.trim().parse().map_err(|_| "lm is not a number")?,
            None => 0,
        };
        // The weights' count, then the size it makes: the whole file, to the byte.
        let weights_end = head_end as u64 + weight_count(conv, kernel, hidden, layers, n_out) * if half { 2 } else { 4 };
        let lex_end = weights_end.checked_add(lex as u64).ok_or("the word list's size overflows")?;
        if lex_end.checked_add(lm_len as u64) != Some(blob.len() as u64) {
            return Err("the size differs from the header's".into());
        }
        let (weights_end, lex_end) = (weights_end as usize, lex_end as usize); // (both inside the file)
        if lm_len > 0 && (lm_len < crate::hwrread::LM_MAGIC.len() || &blob[lex_end..lex_end + 8] != crate::hwrread::LM_MAGIC) {
            return Err("the language model it carries is not one".into());
        }
        let mut w = Weights { blob, at: head_end, half };
        let conv_w = w.take(conv * kernel * nf);
        let conv_b = w.take(conv);
        let mut lstm = Vec::with_capacity(2 * layers);
        for layer in 0..layers {
            let n_in = if layer == 0 { conv } else { 2 * hidden };
            for _ in 0..2 {
                let w_ih = w.take(4 * hidden * n_in);
                let w_hh = w.take(4 * hidden * hidden);
                let b = w.take(4 * hidden);
                lstm.push(Lstm { n_in, w_ih, w_hh, b });
            }
        }
        let out_w = w.take(n_out * 2 * hidden);
        let out_b = w.take(n_out);
        // (the word list: UTF-8 lines, each ended by a newline; what follows the last newline is not a word)
        let lexicon = if lex == 0 {
            String::new()
        } else {
            // (kept as the file has it: a list of short words would take many times its size word by word)
            std::str::from_utf8(&blob[weights_end..lex_end]).map_err(|_| "the word list is not UTF-8")?.to_string()
        };
        let lm = blob[lex_end..].to_vec();
        Ok(Model { conv, kernel, stride, hidden, layers, n_out, alphabet, lexicon, lm, conv_w, conv_b, lstm, out_w, out_b })
    }

    /// The words of its list, most frequent first.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.lexicon.split_inclusive('\n').filter_map(|l| l.strip_suffix('\n'))
    }

    /// How many frames `run` gives for this many feature rows.
    pub fn frames(&self, rows: usize) -> usize {
        if rows == 0 {
            0
        } else {
            (rows + 2 * (self.kernel / 2) - self.kernel) / self.stride + 1
        }
    }

    /// Feature rows to log-probabilities: `frames(x.len())` rows of `n_out`, one after another.
    pub fn run(&self, x: &[[f32; N_FEATURES]]) -> Vec<f32> {
        let frames = self.frames(x.len());
        if frames == 0 {
            return Vec::new();
        }
        let (k, pad) = (self.kernel, (self.kernel / 2) as isize);
        // The convolution, over rows padded with zeros at both ends, and a ReLU.
        let mut h = vec![0f32; frames * self.conv];
        for t in 0..frames {
            for o in 0..self.conv {
                let mut acc = 0f32;
                for kk in 0..k {
                    let row = (t * self.stride + kk) as isize - pad;
                    if row < 0 || row >= x.len() as isize {
                        continue;
                    }
                    let w = &self.conv_w[(o * k + kk) * N_FEATURES..][..N_FEATURES];
                    let xr = &x[row as usize];
                    for f in 0..N_FEATURES {
                        acc += w[f] * xr[f];
                    }
                }
                h[t * self.conv + o] = (acc + self.conv_b[o]).max(0.0);
            }
        }
        let hs = self.hidden;
        let mut n_in = self.conv;
        for layer in 0..self.layers {
            let mut out = vec![0f32; frames * 2 * hs];
            for dir in 0..2 {
                let l = &self.lstm[layer * 2 + dir];
                debug_assert_eq!(l.n_in, n_in);
                lstm_dir(&h, frames, l, hs, dir == 1, &mut out, dir * hs);
            }
            h = out;
            n_in = 2 * hs;
        }
        // The output layer and a log-softmax.
        let no = self.n_out;
        let mut logp = vec![0f32; frames * no];
        matmul_nt(&self.out_w, no, n_in, &h, frames, &mut logp);
        for t in 0..frames {
            let z = &mut logp[t * no..][..no];
            for (o, v) in z.iter_mut().enumerate() {
                *v += self.out_b[o];
            }
            let m = z.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let mut sum = 0f32;
            for v in z.iter_mut() {
                *v -= m;
                sum += v.exp();
            }
            let ls = sum.ln();
            for v in z.iter_mut() {
                *v -= ls;
            }
        }
        logp
    }
}

/// A dot product, in eight running sums so the compiler can use the processor's vector unit.
#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let (a, b) = (&a[..n], &b[..n]);
    let mut acc = [0f32; 8];
    let whole = n / 8 * 8;
    for (pa, pb) in a[..whole].chunks_exact(8).zip(b[..whole].chunks_exact(8)) {
        for k in 0..8 {
            acc[k] += pa[k] * pb[k];
        }
    }
    let mut rest = 0f32;
    for i in whole..n {
        rest += a[i] * b[i];
    }
    ((acc[0] + acc[4]) + (acc[1] + acc[5])) + ((acc[2] + acc[6]) + (acc[3] + acc[7])) + rest
}

fn sigmoid(v: f32) -> f32 {
    1.0 / (1.0 + (-v).exp())
}

/// One direction of one layer over x (frames rows of the layer's inputs), into out (frames rows of 2 hidden) from
/// column `off`. The input's share of every gate is worked out for all frames first (`matmul_nt`, which reads the
/// weights once a line instead of once a frame); the recurrent share, which needs the step before, then step by
/// step, four gates at a time.
fn lstm_dir(x: &[f32], frames: usize, l: &Lstm, hs: usize, backward: bool, out: &mut [f32], off: usize) {
    let n_in = l.n_in;
    let g4 = 4 * hs;
    let mut gx = vec![0f32; frames * g4];
    matmul_nt(&l.w_ih, g4, n_in, x, frames, &mut gx);
    let mut h = vec![0f32; hs];
    let mut c = vec![0f32; hs];
    let mut z = vec![0f32; g4];
    for step in 0..frames {
        let t = if backward { frames - 1 - step } else { step };
        let gt = &gx[t * g4..][..g4];
        matvec4(&l.w_hh, g4, hs, &h, &mut z);
        for r in 0..g4 {
            z[r] = gt[r] + z[r] + l.b[r];
        }
        for j in 0..hs {
            let i = sigmoid(z[j]);
            let f = sigmoid(z[hs + j]);
            let g = z[2 * hs + j].tanh();
            let o = sigmoid(z[3 * hs + j]);
            c[j] = f * c[j] + i * g;
            h[j] = o * c[j].tanh();
        }
        out[t * 2 * hs + off..][..hs].copy_from_slice(&h);
    }
}

/// out[t][r] = w[r] . x[t] for rows of w (rows x n) and frames of x (frames x n): blocks of four rows by four
/// frames, sixteen running sums, so each weight and each input read is used four times.
fn matmul_nt(w: &[f32], rows: usize, n: usize, x: &[f32], frames: usize, out: &mut [f32]) {
    let rows4 = rows / 4 * 4;
    let frames4 = frames / 4 * 4;
    for r in (0..rows4).step_by(4) {
        let (w0, w1, w2, w3) = (&w[r * n..][..n], &w[(r + 1) * n..][..n], &w[(r + 2) * n..][..n], &w[(r + 3) * n..][..n]);
        for t in (0..frames4).step_by(4) {
            let (x0, x1, x2, x3) = (&x[t * n..][..n], &x[(t + 1) * n..][..n], &x[(t + 2) * n..][..n], &x[(t + 3) * n..][..n]);
            let mut a = [[0f32; 4]; 4];
            for k in 0..n {
                let wv = [w0[k], w1[k], w2[k], w3[k]];
                let xv = [x0[k], x1[k], x2[k], x3[k]];
                for i in 0..4 {
                    for j in 0..4 {
                        a[j][i] += wv[i] * xv[j];
                    }
                }
            }
            for j in 0..4 {
                out[(t + j) * rows + r..][..4].copy_from_slice(&a[j]);
            }
        }
        for t in frames4..frames {
            let xt = &x[t * n..][..n];
            for i in 0..4 {
                out[t * rows + r + i] = dot(&w[(r + i) * n..][..n], xt);
            }
        }
    }
    for r in rows4..rows {
        for t in 0..frames {
            out[t * rows + r] = dot(&w[r * n..][..n], &x[t * n..][..n]);
        }
    }
}

/// out[r] = w[r] . v for rows of w (rows x n): four rows at a time, so each read of v is used four times.
fn matvec4(w: &[f32], rows: usize, n: usize, v: &[f32], out: &mut [f32]) {
    let rows4 = rows / 4 * 4;
    let v = &v[..n];
    for r in (0..rows4).step_by(4) {
        let (w0, w1, w2, w3) = (&w[r * n..][..n], &w[(r + 1) * n..][..n], &w[(r + 2) * n..][..n], &w[(r + 3) * n..][..n]);
        let mut a = [[0f32; 4]; 2];
        let n2 = n / 2 * 2;
        for k in (0..n2).step_by(2) {
            for (h, kk) in [k, k + 1].into_iter().enumerate() {
                let x = v[kk];
                a[h][0] += w0[kk] * x;
                a[h][1] += w1[kk] * x;
                a[h][2] += w2[kk] * x;
                a[h][3] += w3[kk] * x;
            }
        }
        for kk in n2..n {
            let x = v[kk];
            a[0][0] += w0[kk] * x;
            a[0][1] += w1[kk] * x;
            a[0][2] += w2[kk] * x;
            a[0][3] += w3[kk] * x;
        }
        for i in 0..4 {
            out[r + i] = a[0][i] + a[1][i];
        }
    }
    for r in rows4..rows {
        out[r] = dot(&w[r * n..][..n], v);
    }
}

/// The most likely output of a frame: its first, when two are as likely (numpy's `argmax`).
fn argmax(row: &[f32]) -> usize {
    let mut best = 0;
    for (i, &v) in row.iter().enumerate() {
        if v > row[best] {
            best = i;
        }
    }
    best
}

/// The text the most likely output of each frame spells: repeats merged, blanks left out.
pub fn best_path(logp: &[f32], n_out: usize, alphabet: &[char]) -> String {
    let mut out = String::new();
    let mut prev = 0;
    for row in logp.chunks_exact(n_out) {
        let v = argmax(row);
        if v != prev && v != 0 {
            out.push(alphabet[v - 1]);
        }
        prev = v;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json_min::{json_get, json_parse, json_string, JsonTok, JsonType};

    const TINY_MODEL: &[u8] = include_bytes!("../../tools/hwr/fixtures/tiny/model.bin");
    const TINY_EXPECTED: &str = include_str!("../../tools/hwr/fixtures/tiny/expected.json");

    /// The fixture as tokens, and a way to walk them.
    struct Doc {
        text: &'static [u8],
        toks: Vec<JsonTok>,
    }

    impl Doc {
        fn new() -> Doc {
            let text = TINY_EXPECTED.as_bytes();
            let mut toks = vec![JsonTok::default(); 200_000];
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
        /// An array's items, in order.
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
        fn nums(&self, arr: i32) -> Vec<f64> {
            self.items(arr).into_iter().map(|i| self.num(i)).collect()
        }
        fn string(&self, tok: i32) -> String {
            let t = &self.toks[tok as usize];
            assert_eq!(t.type_, JsonType::String);
            let mut out = Vec::new();
            assert!(json_string(self.text, t, &mut out, 1 << 16), "the string reads");
            String::from_utf8(out).unwrap()
        }
    }

    #[test]
    fn the_tiny_models_file_reads_as_its_header_says() {
        let m = Model::parse(TINY_MODEL).expect("the fixture's model reads");
        assert_eq!((m.conv, m.kernel, m.stride, m.hidden, m.layers, m.n_out), (6, 7, 3, 5, 2, 96));
        assert_eq!(m.alphabet.len(), 95);
        assert_eq!(m.alphabet[0], ' ');
        assert_eq!(m.alphabet[94], '~');
        assert_eq!(m.words().collect::<Vec<_>>(), ["the", "and", "of"]);
    }

    #[test]
    fn a_broken_model_file_is_refused() {
        assert!(Model::parse(b"").is_err());
        let mut bad = TINY_MODEL.to_vec();
        bad[0] = b'X';
        assert!(Model::parse(&bad).is_err(), "another magic");
        assert!(Model::parse(&TINY_MODEL[..TINY_MODEL.len() - 1]).is_err(), "a byte short");
        let mut long = TINY_MODEL.to_vec();
        long.push(b'\n');
        assert!(Model::parse(&long).is_err(), "a byte over");
        let text = String::from_utf8_lossy(TINY_MODEL).into_owned();
        let at = text.find("format=1").unwrap();
        let mut other = TINY_MODEL.to_vec();
        other[at + 7] = b'2';
        assert!(Model::parse(&other).is_err(), "a format it does not know");
        let at = text.find("dtype=f32").unwrap();
        let mut other = TINY_MODEL.to_vec();
        other[at + 7] = b'6';
        other[at + 8] = b'4';
        assert!(Model::parse(&other).is_err(), "a dtype it does not know");
    }

    /// The tiny model with a language model after its word list, its header naming its length (export.py --lm).
    fn carrying(model: &[u8], lm: &[u8]) -> Vec<u8> {
        let n = u32::from_le_bytes([model[8], model[9], model[10], model[11]]) as usize;
        let mut head = std::str::from_utf8(&model[12..12 + n]).unwrap().trim_end_matches('\n').to_string();
        head.push_str(&format!("\nlm={}\n", lm.len()));
        while (12 + head.len()) % 4 != 0 {
            head.push('\n');
        }
        let mut out = model[..8].to_vec();
        out.extend_from_slice(&(head.len() as u32).to_le_bytes());
        out.extend_from_slice(head.as_bytes());
        out.extend_from_slice(&model[12 + n..]);
        out.extend_from_slice(lm);
        out
    }

    // The Kindle counts in 32 bits: a header whose sizes are each within their limits, and whose weights wrap there
    // to exactly the file's length, passed the size check, and the first weights were taken from past its end.
    #[test]
    fn sizes_that_wrap_at_32_bits_are_refused() {
        let head = "format=1\nfeatures=1\nn_features=4\nconv=16384\nkernel=1\nstride=1\nhidden=16384\nlayers=1\nn_out=2\n\
                    alphabet=61\ndtype=f16\nlexicon=0\n";
        let count = weight_count(16384, 1, 16384, 1, 2);
        assert_eq!(count, 4_295_245_826, "counted whole, whatever a usize holds");
        let mut blob = MAGIC.to_vec();
        blob.extend((head.len() as u32).to_le_bytes());
        blob.extend(head.as_bytes());
        blob.resize(blob.len() + 2 * count as u32 as usize, 0);
        assert!(blob.len() < 600_000);
        assert_eq!(Model::parse(&blob).err().as_deref(), Some("the size differs from the header's"));
        assert!(weight_count(DIM_MAX, DIM_MAX, DIM_MAX, LAYERS_MAX, DIM_MAX) < 1 << 40, "nor do 64 bits wrap at the limits");
    }

    #[test]
    fn a_model_carries_its_language_model() {
        const LM: &[u8] = include_bytes!("../../tools/hwr/fixtures/decode/lm.bin");
        assert!(Model::parse(TINY_MODEL).unwrap().lm.is_empty(), "none in the fixture");
        let blob = carrying(TINY_MODEL, LM);
        let m = Model::parse(&blob).expect("a model with its language model reads");
        assert_eq!(m.lm, LM);
        assert_eq!(m.words().collect::<Vec<_>>(), ["the", "and", "of"], "the word list ends where the language model starts");
        assert!(crate::hwrread::Lm::parse(&m.lm).is_ok(), "and the language model reads");
        assert!(Model::parse(&blob[..blob.len() - 1]).is_err(), "a byte short");
        let mut other = blob.clone();
        let at = other.len() - LM.len();
        other[at] = b'X';
        assert!(Model::parse(&other).is_err(), "what it carries is no language model");
    }

    #[test]
    fn half_floats_read_as_their_values() {
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0xc000), -2.0);
        assert_eq!(f16_to_f32(0x3555), 0.333_251_95);
        assert_eq!(f16_to_f32(0x7bff), 65504.0);
        assert_eq!(f16_to_f32(0x0400), 2f32.powi(-14));
        assert_eq!(f16_to_f32(0x0001), 2f32.powi(-24));
        assert_eq!(f16_to_f32(0x03ff), 1023.0 * 2f32.powi(-24));
        assert_eq!(f16_to_f32(0x8000).to_bits(), (-0.0f32).to_bits());
        assert_eq!(f16_to_f32(0x7c00), f32::INFINITY);
        assert!(f16_to_f32(0x7e00).is_nan());
    }

    #[test]
    fn the_tiny_models_units_read_as_the_reference_reads_them() {
        let m = Model::parse(TINY_MODEL).unwrap();
        let d = Doc::new();
        assert_eq!(d.num(d.get(0, "spec")) as u32, SPEC_VERSION);
        let units = d.items(d.get(0, "units"));
        assert_eq!(units.len(), 3);
        for (ui, &u) in units.iter().enumerate() {
            let strokes: Vec<Vec<Pt>> = d
                .items(d.get(u, "strokes"))
                .into_iter()
                .map(|s| d.items(s).into_iter().map(|p| { let v = d.nums(p); [v[0], v[1]] }).collect())
                .collect();
            let refs: Vec<&[Pt]> = strokes.iter().map(|s| s.as_slice()).collect();
            // The frame, to the 4 places the fixture keeps.
            let f = frame(&refs);
            let want = d.nums(d.get(u, "frame"));
            for (got, want) in [f.a, f.b, f.s].iter().zip(&want) {
                assert!((got - want).abs() <= 0.5e-4 + 1e-9, "unit {ui}: frame {got} against {want}");
            }
            // Every feature row, to its 5 places.
            let fe = features(&refs, None);
            let rows = d.items(d.get(u, "features"));
            assert_eq!(fe.len(), rows.len(), "unit {ui}: rows");
            for (r, (got, &row)) in fe.iter().zip(&rows).enumerate() {
                let want = d.nums(row);
                for c in 0..N_FEATURES {
                    assert!((got[c] as f64 - want[c]).abs() <= 0.5e-5 + 1e-6, "unit {ui} row {r} column {c}: {} against {}", got[c], want[c]);
                }
            }
            // The network: its frames, the best output of each, the first and last frames' log-probabilities.
            let logp = m.run(&fe);
            let frames = d.num(d.get(u, "frames")) as usize;
            assert_eq!(m.frames(fe.len()), frames, "unit {ui}: frames");
            assert_eq!(logp.len(), frames * m.n_out);
            let best: Vec<usize> = d.nums(d.get(u, "best")).into_iter().map(|v| v as usize).collect();
            let got: Vec<usize> = logp.chunks_exact(m.n_out).map(argmax).collect();
            assert_eq!(got, best, "unit {ui}: the best output of each frame");
            for (key, t) in [("logp_first", 0), ("logp_last", frames - 1)] {
                let want = d.nums(d.get(u, key));
                for (o, w) in want.iter().enumerate() {
                    let g = logp[t * m.n_out + o] as f64;
                    assert!((g - w).abs() <= 2e-4, "unit {ui} {key} output {o}: {g} against {w}");
                }
            }
            assert_eq!(best_path(&logp, m.n_out, &m.alphabet), d.string(d.get(u, "text")), "unit {ui}: text");
            // How sure it is of them, from this network's own numbers.
            let sure = crate::hwrread::confidence(&logp.iter().map(|&v| v as f64).collect::<Vec<_>>(), m.n_out);
            let want = d.num(d.get(u, "confidence"));
            assert!((sure - want).abs() <= 2e-6, "unit {ui}: confidence {sure} against {want}");
        }
    }

    /// A trained model on real ink, against what the reference read with it (neither is in the repository: the
    /// weights and the ink are private). GRIMOIRE_HWR_MODEL names a `model.bin`, GRIMOIRE_HWR_UNITS a file of JSON
    /// lines, each a unit's `strokes`, the reference's `rows`, `frames`, `best`, every frame's `logp`, one after
    /// another, and its `confidence` (decode.confidence), which has to fall on the same side of the floor here, but for
    /// one within a hair of it.
    /// Prints the time the reading took, on one core.
    #[test]
    #[ignore]
    fn a_trained_model_reads_real_ink_as_the_reference_does() {
        let (Ok(model), Ok(units)) = (std::env::var("GRIMOIRE_HWR_MODEL"), std::env::var("GRIMOIRE_HWR_UNITS")) else {
            panic!("set GRIMOIRE_HWR_MODEL and GRIMOIRE_HWR_UNITS");
        };
        let m = Model::parse(&std::fs::read(model).unwrap()).unwrap();
        let text = std::fs::read_to_string(units).unwrap();
        // With GRIMOIRE_HWR_LM, the beam search's reading too, against the reference's `beam`.
        let lm = std::env::var("GRIMOIRE_HWR_LM").ok().map(|p| crate::hwrread::Lm::parse(&std::fs::read(p).unwrap()).unwrap());
        let rd = lm.as_ref().map(|lm| crate::hwrread::Reader::new(Some(lm), &m.alphabet).unwrap());
        let (mut beams, mut beams_same) = (0, 0);
        let mut beam_took = std::time::Duration::ZERO;
        let (mut n, mut same, mut near, mut chars, mut worst) = (0, 0, 0, 0usize, 0f64);
        let (mut drawings, mut sides, mut ties, mut worst_sure) = (0, 0, 0, 0f64);
        let mut took = std::time::Duration::ZERO;
        let mut toks = vec![JsonTok::default(); 4_000_000];
        for line in text.lines() {
            let b = line.as_bytes();
            let k = json_parse(b, &mut toks);
            assert!(k > 0);
            let d = Doc { text: Box::leak(b.to_vec().into_boxed_slice()), toks: toks[..k as usize].to_vec() };
            let strokes: Vec<Vec<Pt>> = d
                .items(d.get(0, "strokes"))
                .into_iter()
                .map(|s| d.items(s).into_iter().map(|p| { let v = d.nums(p); [v[0], v[1]] }).collect())
                .collect();
            let refs: Vec<&[Pt]> = strokes.iter().map(|s| s.as_slice()).collect();
            let t0 = std::time::Instant::now();
            let fe = features(&refs, None);
            let logp = m.run(&fe);
            took += t0.elapsed();
            assert_eq!(fe.len(), d.num(d.get(0, "rows")) as usize);
            assert_eq!(m.frames(fe.len()), d.num(d.get(0, "frames")) as usize);
            let want = d.nums(d.get(0, "logp"));
            for (g, w) in logp.iter().zip(&want) {
                worst = worst.max((*g as f64 - w).abs());
            }
            let lp: Vec<f64> = logp.iter().map(|&v| v as f64).collect();
            let (sure, floor) = (crate::hwrread::confidence(&lp, m.n_out), crate::hwrread::DRAWING_FLOOR);
            let sure_there = d.num(d.get(0, "confidence"));
            worst_sure = worst_sure.max((sure - sure_there).abs());
            drawings += (sure_there < floor) as usize;
            if (sure < floor) == (sure_there < floor) {
                sides += 1;
            } else {
                eprintln!("the other side of the floor: {sure} here, {sure_there} there");
                ties += ((sure_there - floor).abs() < 1e-5) as usize;
            }
            if let Some(rd) = &rd {
                let t1 = std::time::Instant::now();
                let got = rd.read(&lp);
                beam_took += t1.elapsed();
                let want = d.string(d.get(0, "beam"));
                beams += 1;
                if got == want {
                    beams_same += 1;
                } else {
                    eprintln!("beam differs: {want:?} here {got:?}");
                }
            }
            let best = d.string(d.get(0, "best"));
            n += 1;
            chars += best.chars().count().max(1);
            let got = best_path(&logp, m.n_out, &m.alphabet);
            if got == best {
                same += 1;
            } else {
                // A frame whose best two outputs the reference gives within a hair of each other may pick the other
                // here: the reading differs, and the margin says by how little.
                let mut margin = f64::INFINITY;
                for (t, row) in logp.chunks_exact(m.n_out).enumerate() {
                    let w = &want[t * m.n_out..][..m.n_out];
                    let a = argmax(row);
                    let b = w.iter().enumerate().fold(0, |bi, (i, v)| if *v > w[bi] { i } else { bi });
                    if a != b {
                        margin = margin.min((w[b] - w[a]).abs());
                    }
                }
                eprintln!("differs: {best:?} here {got:?}; the frames' margin in the reference {margin:.1e}");
                near += (margin < 1e-3) as usize;
            }
        }
        eprintln!(
            "{n} units, {same} read the same, worst log-probability difference {worst:.2e}; {:.1} ms a unit, {:.2} ms a character",
            took.as_secs_f64() * 1e3 / n as f64,
            took.as_secs_f64() * 1e3 / chars as f64
        );
        eprintln!(
            "confidence: worst difference {worst_sure:.2e}; {sides} of {n} on the same side of the floor, {drawings} of the \
             reference's under it"
        );
        if beams > 0 {
            eprintln!("beam search: {beams_same} of {beams} read the same; {:.1} ms a unit", beam_took.as_secs_f64() * 1e3 / beams as f64);
        }
        assert_eq!(same + near, n, "every reading that differs differs at a near tie");
        assert!(worst < 1e-2);
        assert_eq!(sides + ties, n, "a line is a drawing here where it is one there, but at a near tie");
    }

    #[test]
    fn features_of_nothing_are_none_and_a_dot_is_one_row() {
        assert!(features(&[], None).is_empty());
        let empty: &[Pt] = &[];
        assert!(features(&[empty], None).is_empty());
        let dot: &[Pt] = &[[10.0, 20.0]];
        let fe = features(&[dot], None);
        assert_eq!(fe, vec![[0.0, 0.0, 1.0, 0.0]]);
        let m = Model::parse(TINY_MODEL).unwrap();
        assert_eq!(m.frames(0), 0);
        assert!(m.run(&[]).is_empty());
        assert_eq!(m.run(&fe).len(), m.n_out);
    }
}
