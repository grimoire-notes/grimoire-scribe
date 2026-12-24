//! pngread.rs: the PNG reader for every picture Grimoire's own processes decode (2.4): a notebook's pictures
//! (bg/*.png, drawn as paper by the editor, the Library, previews, the mirror, shares and exports), the page
//! pictures KOReader sends (annotate.rs) and the sleep picture its plugin leaves (store.rs). Pure Rust (the png
//! crate, the one the PDF import already writes with): no C parses a picture outside the sandboxed picture worker
//! (picwork.rs), which still reads every other format as it did.
//!
//! What it hands back is the samples the picture worker's decoder gives for the same file, byte for byte, so a
//! picture draws as it always has:
//! - 1, 2, 3 or 4 channels: gray, gray and alpha, RGB, RGB and alpha; a palette is RGB (RGB and alpha with a
//!   transparency chunk), and a colour key (a gray or RGB picture's transparency chunk) is an alpha channel;
//! - 8 bits a sample: fewer bits scaled up (1 bit's 1 is 255), 16 bits cut to their high byte;
//! - interlaced pictures as any other; checksums are not held against a file (the worker never did).
//!
//! Bounded before anything is decoded: the header's size (at most PNG_SIDE_MAX a side, PNG_PIXELS_MAX in all) and
//! what the decode takes (pngread_cost, held to the caller's budget beside the file's own bytes); the decoder's
//! own allocations are held to that budget too (the png crate's limit), so data that inflates past its size fails.

/// The most pixels a side and in all a picture decoded here may have: what the worker takes (bgimage.rs
/// BG_MAX_PIXELS, at most 8192 a side).
pub const PNG_SIDE_MAX: u32 = 8192;
pub const PNG_PIXELS_MAX: u64 = 40_000_000;

/// A PNG's header as this reader takes it: its size and the channels it decodes to (as above).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PngHead {
    pub w: i32,
    pub h: i32,
    pub n: i32,
}

/// Why a picture was not decoded: Bad for the picture's own fault (damaged, unsupported, too big: trying again gives
/// the same), Memory when the memory it needed was not there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngErr {
    Bad(&'static str),
    Memory,
}

const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

fn decoder(data: &[u8], limit: usize, strip16: bool) -> png::Decoder<std::io::Cursor<&[u8]>> {
    let mut d = png::Decoder::new_with_limits(std::io::Cursor::new(data), png::Limits { bytes: limit.max(1 << 16) });
    d.set_transformations(if strip16 { png::Transformations::EXPAND | png::Transformations::STRIP_16 } else { png::Transformations::EXPAND });
    d.ignore_checksums(true);
    d.set_ignore_text_chunk(true);
    d.set_ignore_iccp_chunk(true);
    d
}

fn channels(ct: png::ColorType) -> i32 {
    match ct {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => 3, // (never after EXPAND)
    }
}

/// The header of a PNG (its first chunks, up to its picture data, read; nothing decoded), or None for data that is no
/// PNG this reader takes: not a PNG, damaged before its picture data, or past PNG_SIDE_MAX or PNG_PIXELS_MAX.
pub fn pngread_head(data: &[u8]) -> Option<PngHead> {
    if data.len() < 8 || data[..8] != SIG {
        return None;
    }
    let r = decoder(data, 8 << 20, true).read_info().ok()?;
    let (w, h) = (r.info().width, r.info().height);
    if w == 0 || h == 0 || w > PNG_SIDE_MAX || h > PNG_SIDE_MAX || (w as u64) * (h as u64) > PNG_PIXELS_MAX {
        return None;
    }
    let (ct, _) = r.output_color_type();
    Some(PngHead { w: w as i32, h: h as i32, n: channels(ct) })
}

/// What decoding a picture of this header takes beside its file's bytes: its samples, two rows of the file's
/// widest (16 bits, four channels) for the filters, and the inflater's window and buffers.
pub fn pngread_cost(h: &PngHead) -> usize {
    let (w, ht) = (h.w.max(0) as usize, h.h.max(0) as usize);
    w * ht * h.n.max(1) as usize + 2 * (w * 8 + 1) + (1 << 20)
}

/// A PNG's samples (as above), w * h * n bytes, top row first, with w, h and n: decoded within `budget` bytes beside
/// the file's own (pngread_cost first, and the decoder's own allocations held to it).
pub fn pngread_samples(data: &[u8], budget: usize) -> Result<(Vec<u8>, i32, i32, i32), PngErr> {
    let (px, w, h, n, _) = decode(data, budget, true)?;
    Ok((px, w, h, n))
}

// pngread_samples, and with `strip16` false a 16-bit picture's samples as the file has them (two bytes each, high
// first). The last: the bytes a sample.
fn decode(data: &[u8], budget: usize, strip16: bool) -> Result<(Vec<u8>, i32, i32, i32, usize), PngErr> {
    let bad = PngErr::Bad("a damaged or unsupported picture");
    let head = pngread_head(data).ok_or(PngErr::Bad("not a PNG of at most 8192 pixels a side and 40 megapixels"))?;
    let mut r = decoder(data, budget, strip16).read_info().map_err(|_| bad)?;
    let (ct, depth) = r.output_color_type();
    let bps = if depth == png::BitDepth::Sixteen { 2 } else { 1 };
    let want = head.w as usize * head.h as usize * head.n as usize * bps;
    if pngread_cost(&head) + want - want / bps > budget {
        return Err(PngErr::Bad("too big to decode in the memory Grimoire gives a picture"));
    }
    if channels(ct) != head.n || r.output_buffer_size() != Some(want) {
        return Err(bad);
    }
    let mut buf: Vec<u8> = Vec::new();
    if buf.try_reserve_exact(want).is_err() {
        return Err(PngErr::Memory);
    }
    buf.resize(want, 0);
    let out = r.next_frame(&mut buf).map_err(|e| match e {
        png::DecodingError::LimitsExceeded => PngErr::Bad("a damaged picture (it takes more memory to decode than its size says)"),
        _ => bad,
    })?;
    if out.width as i32 != head.w || out.height as i32 != head.h || out.line_size != head.w as usize * head.n as usize * bps {
        return Err(bad);
    }
    Ok((buf, head.w, head.h, head.n, bps))
}

/// A PNG as one gray channel (w * h bytes), as the worker's decoder makes one of any picture: a colour pixel's luma
/// (77 R + 150 G + 29 B) / 256, alpha left out, worked out at 16 bits for a 16-bit picture and then cut to 8. With
/// w and h.
pub fn pngread_gray(data: &[u8], budget: usize) -> Result<(Vec<u8>, i32, i32), PngErr> {
    let (mut px, w, h, n, bps) = decode(data, budget, false)?;
    let np = w as usize * h as usize;
    let n = n as usize;
    let at = |px: &[u8], k: usize| -> u32 { if bps == 2 { (px[2 * k] as u32) << 8 | px[2 * k + 1] as u32 } else { px[k] as u32 } };
    for i in 0..np {
        let v = if n >= 3 { (at(&px, i * n) * 77 + at(&px, i * n + 1) * 150 + at(&px, i * n + 2) * 29) >> 8 } else { at(&px, i * n) };
        px[i] = if bps == 2 { (v >> 8) as u8 } else { v as u8 };
    }
    px.truncate(np);
    Ok((px, w, h))
}
