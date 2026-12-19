//! Emacs's completion styles over folded texts (Rust only, Grimacs, issue #610): what a minibuffer's input finds,
//! as Emacs 31.1's default `completion-styles` (basic, partial-completion, emacs22; minibuffer.el) find it, with
//! Grimoire's forgiving folding on top (accents and case ignored, and a match inside a word).
//!
//! - basic: the input as one string (spaces at its ends left out): at the text's start, then at a word's start, then
//!   anywhere (Grimoire's three classes, as i18n_match_folded ranks them). With the caret inside the input, the part
//!   after it is found anywhere after the part before it (basic's `point`).
//! - partial-completion: the input cut at `completion-pcm-word-delimiters` ("-_./:| ") and `*` as
//!   completion-pcm--string->pattern cuts it: a word, then anything, then the delimiter, then only delimiters, then
//!   the next word (so `gar pl` finds "Garden plan", `o-r-n` finds "org-roam-node-find"); `*` is anything. Emacs
//!   anchors the first word at the text's start; here a first word at a word's start, then inside a word, are found
//!   too, ranked after.
//! - emacs22: with the caret inside the input and nothing found, what is before the caret, as one string.
//!
//! A text's class (`style_class`) is 6, 5 or 4 for basic (the start, a word's start, inside), 3, 2 or 1 for
//! partial-completion, 0 for no match: a minibuffer lists the higher classes first, ties in the caller's order. An
//! input of one word with the caret at its end has basic's classes only, which are Grimoire's three as they were.

/// The delimiters of completion-pcm-word-delimiters, with `*` (completion-pcm--delim-wild-regex's class).
fn is_delim(b: u8) -> bool {
    matches!(b, b'-' | b'_' | b'.' | b'/' | b':' | b'|' | b' ' | b'*')
}

/// A word starts after anything that is not a letter or a digit (i18n_match_folded's rule).
fn word_start(key: &[u8], at: usize) -> bool {
    at > 0 && key[at - 1] < 0x80 && !key[at - 1].is_ascii_alphanumeric()
}

/// A run of literals found one after another with only delimiters between them (a pattern's `any-delim`): a
/// delimiter and the word after it, or one literal alone. Pieces are joined by anything (`any`, `star`, `point`).
type Piece = Vec<Vec<u8>>;

/// One style's pattern: its pieces, and whether the first is anchored (to be ranked by where it is found) or found
/// anywhere (the pattern begins with a wildcard).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Pat {
    pieces: Vec<Piece>,
    lead: bool,
}

/// An input made into the styles' patterns, once per filter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StyleQuery {
    basic: Pat,
    /// None: one word with the caret at its end (partial-completion finds nothing basic does not)
    pcm: Option<Pat>,
    /// what emacs22 finds (the part before the caret), when the caret is inside the input
    emacs22: Option<Pat>,
}

/// The input as styles see it: `before` and `after` the caret, each folded (i18n_fold_into). Spaces at the input's
/// ends are left out.
pub fn style_query(before: &[u8], after: &[u8]) -> StyleQuery {
    let before = trim_start(before);
    let after_t = trim_end(after);
    let before_t = if after_t.is_empty() { trim_end(before) } else { before };
    let mid = !after_t.is_empty();
    // basic: the part before the caret, then (anywhere after it) the part after it
    let mut basic = Pat { pieces: Vec::new(), lead: true };
    for part in [trim_end(before_t), trim_start(after_t)] {
        if !part.is_empty() {
            basic.pieces.push(vec![part.to_vec()]);
        }
    }
    let one_word = !mid && !before_t.iter().any(|&b| is_delim(b));
    let pcm = (!one_word).then(|| {
        let mut toks = pcm_tokens(before_t);
        if mid {
            toks.push(Tok::Any);
            toks.extend(pcm_tokens(after_t));
        }
        pat_of(&toks)
    });
    let emacs22 = mid.then(|| {
        let b = trim_end(before_t);
        Pat { pieces: if b.is_empty() { Vec::new() } else { vec![vec![b.to_vec()]] }, lead: true }
    });
    StyleQuery { basic, pcm, emacs22 }
}

impl StyleQuery {
    /// Nothing to find with: every text matches.
    pub fn is_empty(&self) -> bool {
        self.basic.pieces.is_empty()
    }

    /// emacs22's own class for a text (3, 2, 1 or 0), used when no text has a class: None when the caret is at the
    /// input's end.
    pub fn emacs22_class(&self, key: &[u8]) -> Option<u8> {
        self.emacs22.as_ref().map(|p| if p.pieces.is_empty() { 1 } else { pat_class(key, p) })
    }
}

/// A folded text's class for the input (module docs): 6 to 4 basic's, 3 to 1 partial-completion's, 0 none.
pub fn style_class(key: &[u8], q: &StyleQuery) -> u8 {
    if q.basic.pieces.is_empty() {
        return 6;
    }
    match pat_class(key, &q.basic) {
        0 => q.pcm.as_ref().map_or(0, |p| pat_class(key, p)),
        c => c + 3,
    }
}

fn trim_start(s: &[u8]) -> &[u8] {
    let n = s.iter().take_while(|b| b.is_ascii_whitespace()).count();
    &s[n..]
}

fn trim_end(s: &[u8]) -> &[u8] {
    let n = s.iter().rev().take_while(|b| b.is_ascii_whitespace()).count();
    &s[..s.len() - n]
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Lit(Vec<u8>),
    /// `any`, `star` and `point`: anything
    Any,
    /// `any-delim`: only delimiters
    AnyDelim,
}

/// completion-pcm--string->pattern (Emacs 31.1): at each delimiter the word before it, `any`, the delimiter and a
/// pending `any-delim` put before the next word; `*` is `star`. A delimiter at the end drops the pending any-delim.
fn pcm_tokens(s: &[u8]) -> Vec<Tok> {
    let mut out = Vec::new();
    let (mut p0, mut pending) = (0, false);
    for p in 0..s.len() {
        if !is_delim(s[p]) {
            continue;
        }
        if p0 != p {
            if pending {
                out.push(Tok::AnyDelim);
            }
            out.push(Tok::Lit(s[p0..p].to_vec()));
        }
        pending = false;
        out.push(Tok::Any);
        if s[p] != b'*' {
            out.push(Tok::Lit(vec![s[p]]));
            pending = true;
        }
        p0 = p + 1;
    }
    if s.len() > p0 {
        if pending {
            out.push(Tok::AnyDelim);
        }
        out.push(Tok::Lit(s[p0..].to_vec()));
    }
    out
}

/// Tokens made into pieces: wildcards in a row are one (`any` if any of them is), literals joined by `any-delim`
/// are one piece. (completion-pcm--pattern->segments joins them so.)
fn pat_of(toks: &[Tok]) -> Pat {
    let mut pat = Pat { pieces: Vec::new(), lead: matches!(toks.first(), Some(Tok::Lit(_))) };
    // (the wildcard since the last literal: None, any-delim (false) or any (true))
    let mut wild: Option<bool> = None;
    for t in toks {
        match t {
            Tok::Any => wild = Some(true),
            Tok::AnyDelim => wild = Some(wild.unwrap_or(false)),
            Tok::Lit(l) => {
                match (wild, pat.pieces.last_mut()) {
                    (Some(false), Some(p)) => p.push(l.clone()),
                    (None, Some(p)) => {
                        // (two literals with nothing between them: one)
                        if let Some(last) = p.last_mut() {
                            last.extend_from_slice(l);
                        }
                    }
                    _ => pat.pieces.push(vec![l.clone()]),
                }
                wild = None;
            }
        }
    }
    pat
}

/// Where `lit` is first found in `key` at or after `from`.
fn find(key: &[u8], from: usize, lit: &[u8]) -> Option<usize> {
    if lit.is_empty() {
        return Some(from.min(key.len()));
    }
    if key.len() < lit.len() {
        return None;
    }
    let first = lit[0];
    (from..=key.len() - lit.len()).find(|&p| key[p] == first && &key[p..p + lit.len()] == lit)
}

/// The piece found exactly at `at`: its end. Each literal after the first comes after only delimiters, and starts
/// where they end (a word's first byte is never a delimiter).
fn piece_at(key: &[u8], at: usize, piece: &Piece) -> Option<usize> {
    let mut pos = at;
    for (i, lit) in piece.iter().enumerate() {
        if i > 0 {
            while pos < key.len() && is_delim(key[pos]) && !key[pos..].starts_with(lit) {
                pos += 1;
            }
        }
        if !key[pos.min(key.len())..].starts_with(lit) {
            return None;
        }
        pos += lit.len();
    }
    Some(pos)
}

/// The piece's first place at or after `from` (its start and end). The first start found ends first, which leaves
/// the most room for what follows.
fn piece_find(key: &[u8], from: usize, piece: &Piece) -> Option<(usize, usize)> {
    let head = piece.first()?;
    let mut p = from;
    loop {
        let s = find(key, p, head)?;
        if let Some(e) = piece_at(key, s, piece) {
            return Some((s, e));
        }
        p = s + 1;
        if p > key.len() {
            return None;
        }
    }
}

/// Every piece found in order from `from`.
fn rest_from(key: &[u8], mut from: usize, pieces: &[Piece]) -> bool {
    for piece in pieces {
        match piece_find(key, from, piece) {
            Some((_, e)) => from = e,
            None => return false,
        }
    }
    true
}

/// A pattern's class for a text: 3 its first piece at the start, 2 at a word's start, 1 anywhere (a pattern that
/// begins with a wildcard: 1), with the rest after it; 0 none. The first place the first piece is found leaves the
/// most room for the rest, so the rest is tried at most twice.
fn pat_class(key: &[u8], pat: &Pat) -> u8 {
    let Some(first) = pat.pieces.first() else { return 1 };
    if !pat.lead {
        return rest_from(key, 0, &pat.pieces) as u8;
    }
    let Some((s, e)) = piece_find(key, 0, first) else { return 0 };
    if !rest_from(key, e, &pat.pieces[1..]) {
        return 0;
    }
    if s == 0 {
        return 3;
    }
    let (s0, mut p) = (s, s);
    while let Some((s, e)) = piece_find(key, p, first) {
        if word_start(key, s) {
            return if s == s0 || rest_from(key, e, &pat.pieces[1..]) { 2 } else { 1 };
        }
        p = s + 1;
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(s: &str) -> StyleQuery {
        style_query(s.as_bytes(), b"")
    }

    fn class(key: &str, query: &str) -> u8 {
        let mut k = Vec::new();
        crate::i18n::i18n_fold_into(key.as_bytes(), &mut k);
        let mut f = Vec::new();
        crate::i18n::i18n_fold_into(query.as_bytes(), &mut f);
        style_class(&k, &style_query(&f, b""))
    }

    // completion-pcm--string->pattern's patterns, as minibuffer.el makes them.
    #[test]
    fn the_patterns_are_emacs_s() {
        let lit = |s: &str| Tok::Lit(s.as_bytes().to_vec());
        assert_eq!(pcm_tokens(b"gar pl"), [lit("gar"), Tok::Any, lit(" "), Tok::AnyDelim, lit("pl")]);
        assert_eq!(pcm_tokens(b"a-"), [lit("a"), Tok::Any, lit("-")]);
        assert_eq!(pcm_tokens(b"a *b"), [lit("a"), Tok::Any, lit(" "), Tok::Any, lit("b")]);
        assert_eq!(pcm_tokens(b"-x"), [Tok::Any, lit("-"), Tok::AnyDelim, lit("x")]);
        assert_eq!(pcm_tokens(b"a  b"), [lit("a"), Tok::Any, lit(" "), Tok::Any, lit(" "), Tok::AnyDelim, lit("b")]);
        let p = pat_of(&pcm_tokens(b"gar pl"));
        assert!(p.lead);
        assert_eq!(p.pieces, vec![vec![b"gar".to_vec()], vec![b" ".to_vec(), b"pl".to_vec()]]);
        assert!(!pat_of(&pcm_tokens(b"-x")).lead);
        // one word with the caret at the end: basic alone
        assert!(q("garden").pcm.is_none());
        assert!(q("gar pl").pcm.is_some());
        assert!(q("gar ").pcm.is_none());
    }

    // A word is basic's three classes as Grimoire ranked them; several words find as partial-completion does,
    // after the texts that hold the input as one string.
    #[test]
    fn classes() {
        assert_eq!(class("Garden plan", "gar"), 6);
        assert_eq!(class("The garden", "gar"), 5);
        assert_eq!(class("Cigars", "gar"), 4);
        assert_eq!(class("Lime", "gar"), 0);
        assert_eq!(class("Garden plan", "garden pl"), 6);
        assert_eq!(class("Garden plan", "gar pl"), 3);
        assert_eq!(class("My garden plan", "gar pl"), 2);
        assert_eq!(class("Cigar planes", "gar pl"), 4);
        assert_eq!(class("Cigars planes", "gar pl"), 1);
        assert_eq!(class("Garden-plan", "gar pl"), 0);
        assert_eq!(class("Garden-plan", "gar-pl"), 3);
        assert_eq!(class("Garden  plan", "gar pl"), 3);
        // the literal delimiter can be past others (`.*?` before it)
        assert_eq!(class("Garden x plan", "gar pl"), 3);
        // "a-b" also finds "array->beginning": any-delim skips delimiters only
        assert_eq!(class("org-roam-node-find", "o-r-n-f"), 3);
        assert_eq!(class("org-roam-node-find", "org-r"), 6);
        assert_eq!(class("org-agenda-redo", "org-r"), 3);
        assert_eq!(class("org-roam", "o-x"), 0);
        // `*` is anything
        assert_eq!(class("Garden plan", "g*n"), 3);
        assert_eq!(class("Garden plan", "*plan"), 1);
        // accents and case
        assert_eq!(class("Café Ölmühle", "cafe olm"), 6);
        assert_eq!(class("Café notes Ölmühle", "caf olm"), 3);
        // a first word inside a word, then the rest after it
        assert_eq!(class("Xgarden plan", "gar pl"), 1);
        // the first place the first word is found is not at a word's start, a later one is
        assert_eq!(class("Cigar, garden plan", "gar pl"), 2);
        // a word's start whose rest does not follow, an inside one whose rest does
        assert_eq!(class("Cigar, planet garish", "gar pl"), 1);
    }

    // The caret inside the input: basic's `point` (the part after the caret anywhere after the part before it),
    // emacs22's part before the caret when nothing else is found.
    #[test]
    fn the_caret_inside() {
        let k = |s: &str| s.as_bytes().to_vec();
        let qq = style_query(b"gar", b"plan");
        assert_eq!(style_class(&k("garden plan"), &qq), 6);
        assert_eq!(style_class(&k("my garden plan"), &qq), 5);
        assert_eq!(style_class(&k("garden"), &qq), 0);
        assert_eq!(qq.emacs22_class(&k("garden")), Some(3));
        assert_eq!(q("gar").emacs22_class(&k("garden")), None);
        // the caret at the start: what is after it, anywhere
        let qs = style_query(b"", b"plan");
        assert_eq!(style_class(&k("garden plan"), &qs), 5);
        assert_eq!(qs.emacs22_class(&k("x")), Some(1));
    }

    // Every growth of an input at its end (a letter, a space, a letter after a space, a delimiter, `*`) finds a
    // part of what the input before it found: the minibuffer may search only those (#606's narrowing).
    #[test]
    fn a_grown_input_finds_a_part_of_what_it_found() {
        let keys = [
            "garden plan", "garden", "my garden plan", "cigar planet", "garden-plan", "garden  plan", "gar p", "g",
            "gardens of plenty", "xgar ypl", "org-roam-node-find", "org-agenda-redo", "o r", "plan garden", "ga*",
            "gar", "gar ", "the gar planet", "cigar, garden plan", "a-b", "a b", "ab", "garp", "gar-p lan",
        ];
        let inputs = ["g", "ga", "gar", "gar ", "gar p", "gar pl", "gar pl ", "gar pl a", "o", "o-", "o-r", "o-r-n", "ga*", "ga*n", "gar-", "gar- ", "a", "a ", "a b"];
        for (i, old) in inputs.iter().enumerate() {
            for new in &inputs[i + 1..] {
                if !new.starts_with(old) {
                    continue;
                }
                let (qo, qn) = (q(old), q(new));
                for k in keys {
                    if style_class(k.as_bytes(), &qn) > 0 {
                        assert!(style_class(k.as_bytes(), &qo) > 0, "{k:?} found by {new:?} but not by {old:?}");
                    }
                }
            }
        }
    }
}
