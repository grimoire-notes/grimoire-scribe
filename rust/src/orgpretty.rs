//! org-pretty (Rust only, Grimacs, issue #524): a text drawn the way the owner's Emacs draws Org, with its markup
//! out of sight. On in Grimacs by default (`M-x org-pretty` turns it off and on; grimacs.ini keeps `pretty=0`), for
//! `.org` and `.md` buffers alike:
//!
//! - a heading's stars (`#` in Markdown) are one ornament, a flower for its level (four, by turns: a black florette,
//!   a white one, a six-petalled one and an eight-petalled one), the stars before it taking no room;
//! - emphasis is shown without its markers (`*bold*`, `/italic/` slanted, `_underline_`, `=verbatim=` and `~code~`,
//!   `+strike+`; Markdown's `**bold**` and `` `code` ``);
//! - a link shows what it says (its description, else its target), underlined, and nothing else of it;
//! - a list's `-`, `+` and `*` are a dash, a ring and a dot; a box stays the box it is drawn as;
//! - `#+title:` goes, its value drawn as the title it is; a rule's dashes go, its line drawn across;
//! - Org's entities (`\alpha`, `\to`, `\times`...) are the characters they stand for.
//!
//! A link, emphasis or an entity the caret is inside shows its markup as it is, so what is edited is what is seen
//! there; a `#+title:` line and a rule while the caret is on them; the rest of the line stays pretty (org-appear's
//! way, issue #561: a link just inserted, the caret right after it, shows its description). A read-only buffer has no
//! caret and every line is pretty. What this module gives is pure: the parts of a line to hide or draw otherwise
//! (`pretty_looks`), the parts that show their markup with the caret in them (`pretty_elems`), the width a glyph
//! takes and its drawing. textview.rs lays them out.

use crate::notelink::NoteLink;
use crate::notemd::{Block, MdLine};
use crate::prelude::*;
use crate::textview::Dialect;

/// A Span's `glyph`: 1 to 4 the flowers by level (a heading's), then a list's bullets, then `G_ENTITY` and up an
/// entity (its index in ENTITIES).
pub const G_FLOWER: u8 = 1;
pub const G_DASH: u8 = 5;
pub const G_RING: u8 = 6;
pub const G_DOT: u8 = 7;
pub const G_ENTITY: u8 = 16;

/// What a part of a line becomes: hidden (no room, nothing drawn), a glyph drawn in its place, or a link's label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pretty {
    Hide,
    Glyph(u8),
    Label,
}

/// A heading's looks alone: its stars but the last hidden, the last drawn as its level's flower. Empty for any other
/// line. The caret on its line keeps them (#550): a heading typed by hand shows its flower at once, as org-bullets
/// draws it.
pub fn heading_looks(s: &str, m: &MdLine, d: Dialect) -> Vec<(usize, usize, Pretty)> {
    let Block::Heading(n) = m.block else { return Vec::new() };
    let (at, n) = (if d == Dialect::Org { 0 } else { m.marker_start }, n as usize);
    if n == 0 || at + n > s.len() {
        return Vec::new();
    }
    vec![(at, at + n - 1, Pretty::Hide), (at + n - 1, at + n, Pretty::Glyph(flower_of(n)))]
}

/// Org's entities org-pretty draws (org-entities.el's names and characters; those every face can draw), sorted by
/// name.
pub const ENTITIES: &[(&str, &str)] = &[
    ("AE", "\u{C6}"),
    ("Delta", "\u{394}"),
    ("Downarrow", "\u{21D3}"),
    ("Gamma", "\u{393}"),
    ("Lambda", "\u{39B}"),
    ("Leftarrow", "\u{21D0}"),
    ("Leftrightarrow", "\u{21D4}"),
    ("Omega", "\u{3A9}"),
    ("Phi", "\u{3A6}"),
    ("Pi", "\u{3A0}"),
    ("Psi", "\u{3A8}"),
    ("Rightarrow", "\u{21D2}"),
    ("S", "\u{A7}"),
    ("Sigma", "\u{3A3}"),
    ("Theta", "\u{398}"),
    ("Uparrow", "\u{21D1}"),
    ("Upsilon", "\u{3A5}"),
    ("Xi", "\u{39E}"),
    ("ae", "\u{E6}"),
    ("alpha", "\u{3B1}"),
    ("and", "\u{2227}"),
    ("approx", "\u{2248}"),
    ("beta", "\u{3B2}"),
    ("bull", "\u{2022}"),
    ("bullet", "\u{2022}"),
    ("cap", "\u{2229}"),
    ("cdot", "\u{B7}"),
    ("cent", "\u{A2}"),
    ("chi", "\u{3C7}"),
    ("copy", "\u{A9}"),
    ("cup", "\u{222A}"),
    ("dagger", "\u{2020}"),
    ("ddagger", "\u{2021}"),
    ("deg", "\u{B0}"),
    ("delta", "\u{3B4}"),
    ("div", "\u{F7}"),
    ("dots", "\u{2026}"),
    ("downarrow", "\u{2193}"),
    ("empty", "\u{2205}"),
    ("emptyset", "\u{2205}"),
    ("epsilon", "\u{3F5}"),
    ("equiv", "\u{2261}"),
    ("eta", "\u{3B7}"),
    ("euro", "\u{20AC}"),
    ("exist", "\u{2203}"),
    ("exists", "\u{2203}"),
    ("forall", "\u{2200}"),
    ("gamma", "\u{3B3}"),
    ("ge", "\u{2265}"),
    ("geq", "\u{2265}"),
    ("gets", "\u{2190}"),
    ("hellip", "\u{2026}"),
    ("in", "\u{2208}"),
    ("infin", "\u{221E}"),
    ("infty", "\u{221E}"),
    ("iota", "\u{3B9}"),
    ("kappa", "\u{3BA}"),
    ("lambda", "\u{3BB}"),
    ("land", "\u{2227}"),
    ("laquo", "\u{AB}"),
    ("ldots", "\u{2026}"),
    ("le", "\u{2264}"),
    ("leftarrow", "\u{2190}"),
    ("leftrightarrow", "\u{2194}"),
    ("leq", "\u{2264}"),
    ("lor", "\u{2228}"),
    ("mdash", "\u{2014}"),
    ("middot", "\u{B7}"),
    ("minus", "\u{2212}"),
    ("mu", "\u{3BC}"),
    ("nabla", "\u{2207}"),
    ("ndash", "\u{2013}"),
    ("ne", "\u{2260}"),
    ("neq", "\u{2260}"),
    ("notin", "\u{2209}"),
    ("nu", "\u{3BD}"),
    ("omega", "\u{3C9}"),
    ("or", "\u{2228}"),
    ("para", "\u{B6}"),
    ("phi", "\u{3C6}"),
    ("pi", "\u{3C0}"),
    ("pm", "\u{B1}"),
    ("pound", "\u{A3}"),
    ("psi", "\u{3C8}"),
    ("raquo", "\u{BB}"),
    ("reg", "\u{AE}"),
    ("rho", "\u{3C1}"),
    ("rightarrow", "\u{2192}"),
    ("sect", "\u{A7}"),
    ("sigma", "\u{3C3}"),
    ("sqrt", "\u{221A}"),
    ("ss", "\u{DF}"),
    ("subset", "\u{2282}"),
    ("supset", "\u{2283}"),
    ("tau", "\u{3C4}"),
    ("theta", "\u{3B8}"),
    ("times", "\u{D7}"),
    ("to", "\u{2192}"),
    ("trade", "\u{2122}"),
    ("uparrow", "\u{2191}"),
    ("upsilon", "\u{3C5}"),
    ("varepsilon", "\u{3B5}"),
    ("varphi", "\u{3D5}"),
    ("varsigma", "\u{3C2}"),
    ("vartheta", "\u{3D1}"),
    ("xi", "\u{3BE}"),
    ("yen", "\u{A5}"),
    ("zeta", "\u{3B6}"),
];

/// The flower of a heading `level` deep (1 the first; after the fourth they come round again), as the owner's
/// org-bullets list has them: a black florette, a white florette, a six-petalled one, an eight-petalled one.
pub fn flower_of(level: usize) -> u8 {
    G_FLOWER + ((level.max(1) - 1) % 4) as u8
}

/// A list item's bullet as org-modern draws it: `-` a dash, `+` a ring, `*` a dot. None for a number.
fn bullet_of(c: u8) -> Option<u8> {
    match c {
        b'-' => Some(G_DASH),
        b'+' => Some(G_RING),
        b'*' => Some(G_DOT),
        _ => None,
    }
}

/// The entities of `s` from `from` to `to`, outside the parts `skip` holds (sorted by their starts): `\name` with a
/// name of ENTITIES, then `{}` (taken with it) or anything but a letter. Linear in the line and the parts, however
/// long the line.
fn entities(s: &str, from: usize, to: usize, skip: &[(usize, usize)], out: &mut Vec<(usize, usize, Pretty)>) {
    let b = s.as_bytes();
    let mut i = from;
    // (the first part that may still hold i: every part before it ends at or before i)
    let mut k = 0;
    while i < to {
        if b[i] != b'\\' {
            i += 1;
            continue;
        }
        while k < skip.len() && skip[k].1 <= i {
            k += 1;
        }
        if k < skip.len() && skip[k].0 <= i {
            i += 1;
            continue;
        }
        let n = b[i + 1..to].iter().take_while(|c| c.is_ascii_alphabetic()).count();
        let name = &s[i + 1..i + 1 + n];
        match ENTITIES.binary_search_by(|(k, _)| k.cmp(&name)) {
            Ok(k) if n > 0 => {
                let mut e = i + 1 + n;
                if s[e..to].starts_with("{}") {
                    e += 2;
                }
                out.push((i, e, Pretty::Glyph(G_ENTITY + k as u8)));
                i = e;
            }
            _ => i += 1 + n,
        }
    }
}

/// The parts of line `s` (read as `m`, its links `links`) org-pretty hides or draws otherwise, in order and never
/// overlapping (where two would, the one that starts first is kept). Empty when the line looks the same pretty.
pub fn pretty_looks(s: &str, m: &MdLine, links: &[NoteLink], d: Dialect) -> Vec<(usize, usize, Pretty)> {
    let org = d == Dialect::Org;
    let b = s.as_bytes();
    let mut v: Vec<(usize, usize, Pretty)> = Vec::new();
    match m.block {
        Block::Heading(_) => v.extend(heading_looks(s, m, d)),
        Block::Title => v.push((m.marker_start, m.marker_end, Pretty::Hide)),
        Block::Item | Block::Task(_) | Block::Partial => {
            if let Some(g) = b.get(m.marker_start).and_then(|&c| bullet_of(c)) {
                v.push((m.marker_start, m.marker_start + 1, Pretty::Glyph(g)));
            }
        }
        Block::Rule => v.push((m.marker_start, s.len(), Pretty::Hide)),
        Block::Plain => {}
        _ => return Vec::new(),
    }
    let mut code: Vec<(usize, usize)> = Vec::new();
    for &(o, c, mk) in &m.emph {
        v.push((o, o + 1, Pretty::Hide));
        v.push((c, c + 1, Pretty::Hide));
        if mk == b'=' || mk == b'~' {
            code.push((o, c + 1));
        }
    }
    for &(o, c) in &m.bold {
        v.push((o, o + 2, Pretty::Hide));
        v.push((c, c + 2, Pretty::Hide));
    }
    for &(o, n, c) in &m.code {
        v.push((o, o + n, Pretty::Hide));
        v.push((c, c + n, Pretty::Hide));
    }
    for l in links {
        let (a, e) = l.desc.unwrap_or(l.target);
        v.push((l.start, a, Pretty::Hide));
        v.push((a, e, Pretty::Label));
        v.push((e, l.end, Pretty::Hide));
        code.push((l.start, l.end));
    }
    if org && s.contains('\\') {
        code.sort_unstable();
        entities(s, m.marker_end.min(s.len()), s.len(), &code, &mut v);
    }
    v.retain(|x| x.0 < x.1 && x.1 <= s.len());
    v.sort_by_key(|x| x.0);
    let mut out: Vec<(usize, usize, Pretty)> = Vec::with_capacity(v.len());
    for x in v {
        if out.last().is_none_or(|l| x.0 >= l.1) {
            out.push(x);
        }
    }
    out
}

/// The parts of line `s` (read as `m`, its links `links`, its looks `looks` from pretty_looks) that show their markup
/// while the caret is in them, as (start, end, line): its links, then its emphasis, then its entities, the caret
/// strictly inside one (`line` false; a link before the emphasis in it, so the caret anywhere in a link shows all of
/// it); a `#+title:` line or a rule whole, the caret anywhere on it (`line` true). A heading's flower and a list's
/// bullet are none: they stay drawn, as org-bullets draws them.
pub fn pretty_elems(s: &str, m: &MdLine, links: &[NoteLink], looks: &[(usize, usize, Pretty)]) -> Vec<(usize, usize, bool)> {
    if matches!(m.block, Block::Title | Block::Rule) {
        return vec![(0, s.len(), true)];
    }
    let mut v: Vec<(usize, usize, bool)> = links.iter().map(|l| (l.start, l.end, false)).collect();
    v.extend(m.emph.iter().map(|&(o, c, _)| (o, c + 1, false)));
    v.extend(m.bold.iter().map(|&(o, c)| (o, c + 2, false)));
    v.extend(m.code.iter().map(|&(o, n, c)| (o, c + n, false)));
    v.extend(looks.iter().filter(|&&(_, _, p)| matches!(p, Pretty::Glyph(g) if g >= G_ENTITY)).map(|&(a, b, _)| (a, b, false)));
    v.retain(|&(a, b, _)| a < b && b <= s.len());
    v
}

// ---- drawing ----

/// The room glyph `g` takes in face `f` at `px`: a flower a little wider than the face's capitals are tall, a bullet
/// what a dash takes, an entity its character's width.
pub fn glyph_w(g: u8, f: FontFace, px: f32) -> i32 {
    let asc = font_ascent(FontFace::Regular, px);
    match g {
        G_FLOWER..=4 => (asc as f32 * 1.15).round() as i32,
        G_DASH..=G_DOT => font_measure(f, px, "\u{2013}").max(asc * 3 / 4),
        _ => font_measure(f, px, entity_text(g)),
    }
}

/// The characters an entity's glyph stands for.
pub fn entity_text(g: u8) -> &'static str {
    ENTITIES.get(g.wrapping_sub(G_ENTITY) as usize).map_or("", |e| e.1)
}

/// Directions round a flower: five from the top, six, eight (x, y on a unit circle, y down).
const FIVE: [(f32, f32); 5] = [(0.0, -1.0), (0.951_056_5, -0.309_017), (0.587_785_3, 0.809_017), (-0.587_785_3, 0.809_017), (-0.951_056_5, -0.309_017)];
const SIX: [(f32, f32); 6] = [(0.0, -1.0), (0.866_025_4, -0.5), (0.866_025_4, 0.5), (0.0, 1.0), (-0.866_025_4, 0.5), (-0.866_025_4, -0.5)];
const EIGHT: [(f32, f32); 8] = [(0.0, -1.0), (0.707_106_8, -0.707_106_8), (1.0, 0.0), (0.707_106_8, 0.707_106_8), (0.0, 1.0), (-0.707_106_8, 0.707_106_8), (-1.0, 0.0), (-0.707_106_8, -0.707_106_8)];

/// Petals: a disc of `pr` at `d` from the centre in each direction, `gray` (white ones cut into black ones).
fn petals(c: &mut Canvas, cx: f32, cy: f32, dirs: &[(f32, f32)], d: f32, pr: f32, gray: u8) {
    for &(x, y) in dirs {
        canvas_disc_aa(c, cx + x * d, cy + y * d, pr, gray, 1.0);
    }
}

/// A flower (1 to 4) of radius r at (cx, cy), drawn as vector shapes (no face has them).
fn flower(c: &mut Canvas, cx: f32, cy: f32, r: f32, g: u8) {
    let t = (r * 0.16).max(1.5);
    match g {
        // a black florette: five round petals and a white eye
        1 => {
            petals(c, cx, cy, &FIVE, r * 0.52, r * 0.46, 0);
            canvas_disc_aa(c, cx, cy, r * 0.2, 255, 1.0);
        }
        // a white florette: five petals drawn round, a ring for its eye
        2 => {
            petals(c, cx, cy, &FIVE, r * 0.52, r * 0.46, 0);
            petals(c, cx, cy, &FIVE, r * 0.52, r * 0.46 - t, 255);
            canvas_disc_aa(c, cx, cy, r * 0.24, 0, 1.0);
            canvas_disc_aa(c, cx, cy, r * 0.24 - t, 255, 1.0);
        }
        // six petals, black and white by turns, a black eye
        3 => {
            petals(c, cx, cy, &SIX, r * 0.56, r * 0.42, 0);
            let white: Vec<(f32, f32)> = SIX.iter().copied().skip(1).step_by(2).collect();
            petals(c, cx, cy, &white, r * 0.56, r * 0.42 - t, 255);
            canvas_disc_aa(c, cx, cy, r * 0.22, 0, 1.0);
        }
        // eight long petals round a white ring and a black eye
        _ => {
            petals(c, cx, cy, &EIGHT, r * 0.72, r * 0.26, 0);
            petals(c, cx, cy, &EIGHT, r * 0.48, r * 0.24, 0);
            canvas_disc_aa(c, cx, cy, r * 0.34, 255, 1.0);
            canvas_disc_aa(c, cx, cy, r * 0.2, 0, 1.0);
        }
    }
}

/// Glyph `g` drawn in the room `w` from x on the baseline `base` (the face's ascent `asc`), the face and size for an
/// entity's characters, `gray` the text's.
#[allow(clippy::too_many_arguments)]
pub fn glyph_draw(c: &mut Canvas, g: u8, f: FontFace, px: f32, x: i32, base: i32, asc: i32, w: i32, gray: u8) {
    let (cx, a) = (x as f32 + w as f32 / 2.0, asc as f32);
    match g {
        G_FLOWER..=4 => flower(c, cx, base as f32 - a * 0.42, a * 0.56, g),
        G_DASH => {
            let t = (a * 0.09).max(2.0);
            canvas_line_aa(c, cx - w as f32 * 0.3, base as f32 - a * 0.36, cx + w as f32 * 0.3, base as f32 - a * 0.36, t, 0);
        }
        G_RING => {
            let (r, t) = (a * 0.19, (a * 0.08).max(1.5));
            canvas_disc_aa(c, cx, base as f32 - a * 0.36, r, 0, 1.0);
            canvas_disc_aa(c, cx, base as f32 - a * 0.36, r - t, 255, 1.0);
        }
        G_DOT => canvas_disc_aa(c, cx, base as f32 - a * 0.36, a * 0.17, 0, 1.0),
        _ => {
            font_draw(c, f, px, x, base, entity_text(g), gray);
        }
    }
}

/// Synthetic italic: the pixels of a part drawn upright from x0 to x1 (the row's rect `r`, the baseline `base`)
/// leaned right, a row moved by a fifth of its height over the line's foot. No face of Grimoire's has an italic.
pub fn lean(c: &mut Canvas, r: Rect, x0: i32, x1: i32) {
    let foot = r.y + r.h;
    let clip = rect_intersect(r, Rect::new(0, 0, c.w, c.h));
    for y in clip.y..clip.y + clip.h {
        let k = ((foot - y) as f32 * 0.2) as i32;
        if k <= 0 {
            continue;
        }
        let row = (y * c.stride) as usize;
        let (a, e) = (x0.max(clip.x), x1.min(clip.x + clip.w));
        for x in (a..e).rev() {
            let to = x + k;
            if to < clip.x + clip.w {
                c.px[row + to as usize] = c.px[row + x as usize].min(if to < e { 255 } else { c.px[row + to as usize] });
            }
        }
        for x in a..(a + k).min(e) {
            c.px[row + x as usize] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notelink::links_in_line;
    use crate::notemd::{md_line_after, Carry};
    use crate::orgline::org_line_after;

    fn looks(s: &str, d: Dialect) -> Vec<(String, Pretty)> {
        let m = if d == Dialect::Org { org_line_after(s, Carry::None) } else { md_line_after(s, Carry::None) };
        let links = links_in_line(s, d);
        pretty_looks(s, &m, &links, d).into_iter().map(|(a, b, p)| (s[a..b].to_string(), p)).collect()
    }

    use Pretty::*;

    // A heading's stars: one flower for its level, the rest hidden; four flowers, then round again; Markdown's `#`
    // the same.
    #[test]
    fn headings_are_flowers_by_level() {
        assert_eq!(looks("* One", Dialect::Org), [("*".into(), Glyph(1))]);
        assert_eq!(looks("*** Three", Dialect::Org), [("**".into(), Hide), ("*".into(), Glyph(3))]);
        assert_eq!(looks("***** Five", Dialect::Org), [("****".into(), Hide), ("*".into(), Glyph(1))]);
        assert_eq!(looks("## Two", Dialect::Md), [("#".into(), Hide), ("#".into(), Glyph(2))]);
        assert_eq!((1..=8).map(flower_of).collect::<Vec<_>>(), [1, 2, 3, 4, 1, 2, 3, 4]);
    }

    // Emphasis markers hidden, what they hold kept; Markdown's bold and code markers too.
    #[test]
    fn emphasis_markers_go() {
        let l = looks("a *b* /c/ _d_ =e= ~f~ +g+", Dialect::Org);
        assert_eq!(l.iter().filter(|x| x.1 == Hide).count(), 12);
        assert!(l.iter().all(|x| x.1 == Hide && x.0.len() == 1));
        let l = looks("x **bold** and `code`", Dialect::Md);
        assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["**", "**", "`", "`"]);
    }

    // A link shows its description (or its target), the rest of it hidden; no entity is read inside one or in code.
    #[test]
    fn links_show_their_label_only() {
        let l = looks("See [[id:F1E2][Waves]] now", Dialect::Org);
        assert_eq!(l, [("[[id:F1E2][".into(), Hide), ("Waves".into(), Label), ("]]".into(), Hide)]);
        let l = looks("[[https://example.org]]", Dialect::Org);
        assert_eq!(l, [("[[".into(), Hide), ("https://example.org".into(), Label), ("]]".into(), Hide)]);
        let l = looks("a [d](x.md) b", Dialect::Md);
        assert_eq!(l, [("[".into(), Hide), ("d".into(), Label), ("](x.md)".into(), Hide)]);
        assert_eq!(looks("=\\alpha=", Dialect::Org).len(), 2, "no entity in verbatim");
    }

    // Bullets, boxes, the title, a rule; lines org-pretty leaves alone.
    #[test]
    fn bullets_title_and_rules() {
        assert_eq!(looks("- a", Dialect::Org), [("-".into(), Glyph(G_DASH))]);
        assert_eq!(looks("  + b", Dialect::Org), [("+".into(), Glyph(G_RING))]);
        assert_eq!(looks("  * c", Dialect::Org), [("*".into(), Glyph(G_DOT))]);
        assert_eq!(looks("- [X] done", Dialect::Org), [("-".into(), Glyph(G_DASH))]);
        assert_eq!(looks("* c", Dialect::Md), [("*".into(), Glyph(G_DOT))]);
        assert!(looks("1. one", Dialect::Org).is_empty());
        assert_eq!(looks("#+title: Waves", Dialect::Org), [("#+title: ".into(), Hide)]);
        assert_eq!(looks("-----", Dialect::Org), [("-----".into(), Hide)]);
        assert_eq!(looks("---", Dialect::Md), [("---".into(), Hide)]);
        for s in ["#+filetags: :a:", ":PROPERTIES:", "# a comment", "| a | *b* |", "plain words"] {
            assert!(looks(s, Dialect::Org).is_empty(), "{s}");
        }
    }

    // Entities: `\name` then `{}` or no letter; unknown names and longer words left as they are.
    #[test]
    fn entities_are_their_characters() {
        let l = looks("\\alpha{}beta \\to x \\alphabet \\nope", Dialect::Org);
        assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["\\alpha{}", "\\to"]);
        assert_eq!(entity_text(match l[0].1 { Glyph(g) => g, _ => 0 }), "\u{3B1}");
        assert!(looks("\\alpha", Dialect::Md).is_empty(), "Markdown has none");
        assert!(ENTITIES.windows(2).all(|w| w[0].0 < w[1].0), "sorted for the search");
        assert!(ENTITIES.len() + G_ENTITY as usize <= 255);
        // (between, before and after links and verbatim, in any order of their parts: only those outside them)
        let l = looks("\\pi [[x][\\beta]] =\\mu= \\to [[\\nu]] ~\\xi~ \\deg", Dialect::Org);
        let ents: Vec<&str> = l.iter().filter(|x| matches!(x.1, Glyph(g) if g >= G_ENTITY)).map(|x| x.0.as_str()).collect();
        assert_eq!(ents, ["\\pi", "\\to", "\\deg"]);
        // (a long line of them, links and verbatim between, read in one pass)
        let long = "\\alpha [[a]] =v= ".repeat(12_000);
        let t = std::time::Instant::now();
        let l = looks(&long, Dialect::Org);
        assert_eq!(l.iter().filter(|x| matches!(x.1, Glyph(g) if g >= G_ENTITY)).count(), 12_000);
        assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
    }

    // Every entity's character is one the faces draw (their own, or Terminess's), in both themes.
    #[test]
    fn every_entity_draws() {
        assert_eq!(font_init(), 0);
        for theme in UiTheme::ALL {
            font_set_theme(theme);
            for (name, t) in ENTITIES {
                let cp = t.chars().next().unwrap() as u32;
                assert!(font_has_glyph(FontFace::Regular, cp) && font_has_glyph(FontFace::Bold, cp), "{name} U+{cp:04X}");
            }
        }
        font_set_theme(UiTheme::Gothic);
    }

    // The flowers and bullets draw ink inside their room on the row, and the lean moves ink right.
    #[test]
    fn glyphs_draw_inside_their_room() {
        assert_eq!(font_init(), 0);
        let px = 44.0;
        let asc = font_ascent(FontFace::Regular, px);
        for g in [1, 2, 3, 4, G_DASH, G_RING, G_DOT] {
            let mut c = Canvas::default();
            assert_eq!(canvas_init(&mut c, 200, 100), 0);
            let w = glyph_w(g, FontFace::Regular, px);
            assert!(w > 0 && w < 100, "{g} {w}");
            glyph_draw(&mut c, g, FontFace::Regular, px, 50, 70, asc, w, 0);
            let ink: Vec<(i32, i32)> = (0..100).flat_map(|y| (0..200).map(move |x| (x, y))).filter(|&(x, y)| c.px[(y * c.stride + x) as usize] < 128).collect();
            assert!(!ink.is_empty(), "{g}: ink");
            // (a flower may reach a little below the baseline, as a letter's descent does)
            assert!(ink.iter().all(|&(x, y)| x >= 50 && x < 50 + w && y >= 70 - asc - 2 && y <= 70 + asc / 5), "{g}: inside");
        }
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 100, 40), 0);
        canvas_fill(&mut c, Rect::new(10, 0, 4, 40), 0);
        lean(&mut c, Rect::new(0, 0, 100, 40), 10, 14);
        assert_eq!(c.px[(39 * c.stride + 10) as usize], 0, "the foot stays");
        assert_eq!(c.px[(1 * c.stride + 10) as usize], 255, "the top leans right");
        assert_eq!(c.px[(1 * c.stride + 17) as usize], 0);
    }
}
