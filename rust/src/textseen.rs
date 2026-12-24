//! A text some of whose links show their words alone, and the caret in it (Rust only, issue #405): in a page's box typed
//! in, a link's target and brackets are drawn only while the caret is in that link. What is not drawn is stepped over as if
//! it were not there: a key that goes by characters or words does so on the text as it is seen, and a selection takes such
//! a link whole or not at all, so what is copied or cut is always a whole link.
//!
//! Pure: the host (editor/texttool.rs) says which links are shut, the same it draws so, and asks here before the editing
//! core (textkeys.rs), which knows nothing of it.

use crate::keyboard::KbInput;
use crate::textedit::{next_char, prev_char, word_left, word_right, Sel, TextBuf};
use crate::textkeys::{Did, EditKey};

/// A link with more to it than its words, bytes of the text: all of it, and its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkSpan {
    pub start: usize,
    pub end: usize,
    pub words: (usize, usize),
}

impl LinkSpan {
    /// Between its first byte and its last: at either end the caret is beside it.
    fn holds(&self, at: usize) -> bool {
        self.start < at && at < self.end
    }
}

/// The link that shows where it goes: the one that holds the caret, or both ends of what is selected.
pub fn link_open(links: &[LinkSpan], sel: Sel) -> Option<usize> {
    links.iter().find(|l| l.holds(sel.caret) && l.holds(sel.anchor)).map(|l| l.start)
}

/// The text as it is seen: its parts that are drawn, one after the other.
struct Seen<'a> {
    shut: &'a [LinkSpan],
    parts: Vec<(usize, usize)>,
    text: String,
    len: usize,
}

impl Seen<'_> {
    fn of<'a>(text: &str, shut: &'a [LinkSpan]) -> Seen<'a> {
        let b = text.as_bytes();
        let mut parts = Vec::with_capacity(2 * shut.len() + 1);
        let mut at = 0;
        for l in shut {
            parts.push((at, l.start));
            at = l.words.0;
            // (a bracket in the words is written after a backslash)
            for i in l.words.0..l.words.1.saturating_sub(1) {
                if b[i] == b'\\' && matches!(b[i + 1], b'[' | b']') && i >= at {
                    parts.push((at, i));
                    at = i + 1;
                }
            }
            parts.push((at, l.words.1));
            at = l.end;
        }
        parts.push((at, text.len()));
        parts.retain(|p| p.0 < p.1);
        let text_seen = parts.iter().map(|&(s, e)| &text[s..e]).collect();
        Seen { shut, parts, text: text_seen, len: text.len() }
    }
    /// How much is seen before byte `at` of the text.
    fn before(&self, at: usize) -> usize {
        self.parts.iter().map(|&(s, e)| at.clamp(s, e) - s).sum()
    }
    /// The byte of the text that place q of the seen one is at: where something not drawn is there, the side of it that
    /// is outside the link.
    fn at(&self, q: usize) -> usize {
        let (mut lo, mut hi, mut n) = (0, self.len, 0);
        for &(s, e) in &self.parts {
            if n < q && q <= n + (e - s) {
                lo = s + (q - n);
            }
            if n <= q && q < n + (e - s) {
                hi = s + (q - n);
                break;
            }
            n += e - s;
        }
        let out = self.shut.iter().flat_map(|l| [l.start, l.end]).find(|&p| lo <= p && p <= hi);
        if lo == hi { lo } else { out.unwrap_or(lo) }
    }
    /// What goes when q0..q1 of the seen text does, from the last to the first: a link none of whose words are left goes
    /// whole, of any other its words alone, each bracket with its backslash.
    fn taken(&self, q0: usize, q1: usize) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        let mut n = 0;
        for &(s, e) in &self.parts {
            let (a, b) = (q0.clamp(n, n + e - s), q1.clamp(n, n + e - s));
            if a < b {
                let escaped = a == n && self.shut.iter().any(|l| l.words.0 < s && s < l.words.1);
                out.push((s + a - n - escaped as usize, s + b - n));
            }
            n += e - s;
        }
        for l in self.shut {
            let (a, b) = (self.before(l.words.0), self.before(l.words.1));
            if a < b && q0 <= a && b <= q1 {
                out.push((l.start, l.end));
            }
        }
        out.sort_unstable();
        let mut one: Vec<(usize, usize)> = Vec::new();
        for r in out {
            match one.last_mut() {
                Some(l) if r.0 <= l.1 => l.1 = l.1.max(r.1),
                _ => one.push(r),
            }
        }
        one.reverse();
        one
    }
}

/// What a key that goes by characters or words does where links are shut; None for any other, which does what it does in
/// every text.
pub(crate) fn seen_act(buf: &mut TextBuf, shut: &[LinkSpan], key: EditKey, readonly: bool) -> Option<Did> {
    use EditKey::*;
    if shut.is_empty() {
        return None;
    }
    let (back, word, extend, takes) = match key {
        Kb(KbInput::Left(x)) => (true, false, x, false),
        Kb(KbInput::Right(x)) => (false, false, x, false),
        WordLeft(x) => (true, true, x, false),
        WordRight(x) => (false, true, x, false),
        Kb(KbInput::Backspace) => (true, false, false, true),
        Delete => (false, false, false, true),
        DeleteWordBack => (true, true, false, true),
        DeleteWordForward => (false, true, false, true),
        _ => return None,
    };
    if takes && (readonly || buf.has_selection()) || !extend && !word && !takes && buf.has_selection() {
        return None; // (what is selected goes, or is let go of, as anywhere)
    }
    let s = Seen::of(buf.text(), shut);
    let q = s.before(buf.caret());
    let to = match (word, back) {
        (true, true) => word_left(&s.text, q),
        (true, false) => word_right(&s.text, q),
        (false, true) => prev_char(&s.text, q),
        (false, false) => next_char(&s.text, q),
    };
    if !takes {
        let (was, to) = (buf.sel(), if to == q { buf.caret() } else { s.at(to) });
        buf.set_caret(to, extend);
        return Some(if buf.sel() == was { Did::Nothing } else { Did::Moved });
    }
    let gone = s.taken(q.min(to), q.max(to));
    for &(from, to) in &gone {
        buf.set_caret(from, false);
        buf.set_caret(to, true);
        buf.replace_selection("");
    }
    Some(if gone.is_empty() { Did::Nothing } else { Did::Edited })
}

/// Backspace, or Delete, between the brackets of the link `open` once its words are gone takes what is left of it. Asked
/// before seen_act, which takes a letter wherever another link is shut.
pub(crate) fn empty_link_act(buf: &mut TextBuf, links: &[LinkSpan], open: Option<usize>, key: EditKey) -> Option<Did> {
    let takes = matches!(key, EditKey::Kb(KbInput::Backspace) | EditKey::Delete | EditKey::DeleteWordBack | EditKey::DeleteWordForward);
    let l = links.iter().find(|l| Some(l.start) == open)?;
    if !takes || buf.has_selection() || buf.caret() != l.start + 1 || !buf.text()[l.start..].starts_with("[](") {
        return None;
    }
    buf.set_caret(l.start, false);
    buf.set_caret(l.end, true);
    buf.replace_selection("");
    Some(Did::Edited)
}

/// After the caret was moved: put beside a shut link when it came to a part of it that is not drawn, and a selection that
/// has one end in a link takes the link whole, or lets go of it when its end came `back` over it (None: whichever holds
/// more, for a place tapped or dragged to).
pub fn links_kept_whole(buf: &mut TextBuf, links: &[LinkSpan], open: Option<usize>, back: Option<bool>) {
    let was = buf.sel();
    let mut to = was;
    for l in links {
        match (l.holds(was.caret), l.holds(was.anchor)) {
            (true, false) => to.caret = if back.unwrap_or(was.caret < was.anchor) { l.start } else { l.end },
            (false, true) => to.anchor = if was.caret > was.anchor { l.start } else { l.end },
            (true, true) if was.caret == was.anchor && open != Some(l.start) => {
                let at = if was.caret <= l.words.0 {
                    l.start
                } else if was.caret >= l.words.1 {
                    l.end
                } else {
                    was.caret
                };
                (to.caret, to.anchor) = (at, at);
            }
            _ => {}
        }
    }
    if to != was {
        let x = buf.goal_x;
        buf.set_sel(Sel { at_end: false, ..to });
        buf.goal_x = x; // (Up and Down keep theirs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pagetext::text_link_spans;

    /// A text with its caret at `|` and, when something is selected, its anchor at `^`.
    fn buf_of(t: &str) -> TextBuf {
        let mut text = t.replace(['|', '^'], "");
        let mut b = TextBuf::new(&std::mem::take(&mut text));
        let at = |c: char, o: char| t.find(c).map(|i| i - t[..i].matches(o).count());
        let caret = at('|', '^').unwrap();
        b.set_caret(at('^', '|').unwrap_or(caret), false);
        b.set_caret(caret, true);
        b
    }
    fn shown(b: &TextBuf) -> String {
        let mut t = b.text().to_string();
        let (c, a) = (b.caret(), b.anchor());
        for (at, mark) in if c >= a { [(c, "|"), (a, "^")] } else { [(a, "^"), (c, "|")] } {
            if mark == "|" || c != a {
                t.insert_str(at, mark);
            }
        }
        t
    }
    /// What `key` makes of it, as the Text tool has it done.
    fn after(t: &str, key: EditKey) -> String {
        let mut b = buf_of(t);
        let links = text_link_spans(b.text());
        let open = link_open(&links, b.sel());
        let shut: Vec<LinkSpan> = links.iter().filter(|l| Some(l.start) != open).copied().collect();
        let was = b.caret();
        let did = empty_link_act(&mut b, &links, open, key).or_else(|| seen_act(&mut b, &shut, key, false)).unwrap_or_else(|| {
            let ok = match key {
                EditKey::Kb(KbInput::Left(x)) => b.move_char(true, false, x),
                EditKey::Kb(KbInput::Right(x)) => b.move_char(false, false, x),
                EditKey::Kb(KbInput::Backspace) => b.backspace(),
                EditKey::Delete => b.delete_forward(),
                EditKey::DeleteWordBack => b.delete_word(false),
                EditKey::WordRight(x) => b.move_char(false, true, x),
                _ => unreachable!(),
            };
            if ok { Did::Moved } else { Did::Nothing }
        });
        if did == Did::Moved {
            let back = b.caret() < was;
            links_kept_whole(&mut b, &links, open, Some(back));
        }
        shown(&b)
    }
    const LEFT: EditKey = EditKey::Kb(KbInput::Left(false));
    const RIGHT: EditKey = EditKey::Kb(KbInput::Right(false));
    const SHIFT_LEFT: EditKey = EditKey::Kb(KbInput::Left(true));
    const SHIFT_RIGHT: EditKey = EditKey::Kb(KbInput::Right(true));
    const BACK: EditKey = EditKey::Kb(KbInput::Backspace);

    #[test]
    fn a_step_goes_over_what_is_not_seen() {
        assert_eq!(after("at |[the pier](id:A) now", RIGHT), "at [t|he pier](id:A) now");
        assert_eq!(after("at [the pier](id:A)| now", LEFT), "at [the pie|r](id:A) now");
        assert_eq!(after("at [the pier](id:A) |now", LEFT), "at [the pier](id:A)| now");
        assert_eq!(after("|at [the pier](id:A)", RIGHT), "a|t [the pier](id:A)");
        // in the link everything is seen, and stepped through
        assert_eq!(after("[the pier|](id:A) now", RIGHT), "[the pier]|(id:A) now");
        assert_eq!(after("[|the pier](id:A) now", LEFT), "|[the pier](id:A) now");
        // one letter: from side to side; two links that touch; a bracket in the words
        assert_eq!(after("|[a](id:A)", RIGHT), "[a](id:A)|");
        assert_eq!(after("[a](id:A)|[b](id:B)", LEFT), "|[a](id:A)[b](id:B)");
        assert_eq!(after("[a](id:A)|[b](id:B)", RIGHT), "[a](id:A)[b](id:B)|");
        assert_eq!(after("|[\\[x\\] y](id:A)", RIGHT), "[\\[|x\\] y](id:A)");
        assert_eq!(after("see |[[Harbour]]", RIGHT), "see [[H|arbour]]");
        // by words
        assert_eq!(after("at [the pier](id:A)| now", EditKey::WordLeft(false)), "at [the |pier](id:A) now");
        assert_eq!(after("at| [pier](id:A) now", EditKey::WordRight(false)), "at [pier](id:A)| now");
        assert_eq!(after("at [pier](id:A) now|", EditKey::WordLeft(false)), "at [pier](id:A) |now");
        // an address by itself has nothing hidden
        assert_eq!(after("|https://a.example", RIGHT), "h|ttps://a.example");
    }

    #[test]
    fn a_selection_has_a_link_whole() {
        assert_eq!(after("at |[the pier](id:A) now", SHIFT_RIGHT), "at ^[the pier](id:A)| now");
        assert_eq!(after("at ^[the pier](id:A)| now", SHIFT_LEFT), "at |[the pier](id:A) now");
        assert_eq!(after("at [the pier](id:A)| now", SHIFT_LEFT), "at |[the pier](id:A)^ now");
        // inside one it is letters; from inside one to out of it, the whole link
        assert_eq!(after("[the |pier](id:A)", SHIFT_RIGHT), "[the ^p|ier](id:A)");
        assert_eq!(after("[|t^he pier](id:A)", SHIFT_LEFT), "|[the pier](id:A)^");
        // where a pen is dragged to
        let mut b = buf_of("at ^[the| pier](id:A) now");
        links_kept_whole(&mut b, &text_link_spans("at [the pier](id:A) now"), None, None);
        assert_eq!(shown(&b), "at ^[the pier](id:A)| now");
        assert_eq!(b.selected(), "[the pier](id:A)");
        // a tap at the words' end, and at their start, is beside the link
        for (tapped, put) in [("at [the pier|](id:A)", "at [the pier](id:A)|"), ("at [|the pier](id:A)", "at |[the pier](id:A)"), ("at [th|e pier](id:A)", "at [th|e pier](id:A)")] {
            let mut b = buf_of(tapped);
            let links = text_link_spans(b.text());
            links_kept_whole(&mut b, &links, None, None);
            assert_eq!(shown(&b), put);
        }
    }

    #[test]
    fn what_is_taken_at_a_links_edge_is_a_letter_seen() {
        assert_eq!(after("at [the pier](id:A)| now", BACK), "at [the pie|](id:A) now");
        assert_eq!(after("at |[the pier](id:A) now", EditKey::Delete), "at [|he pier](id:A) now");
        assert_eq!(after("at |[the pier](id:A) now", BACK), "at|[the pier](id:A) now");
        assert_eq!(after("at [the pier](id:A)| now", EditKey::Delete), "at [the pier](id:A)|now");
        assert_eq!(after("at [the pier](id:A)| now", EditKey::DeleteWordBack), "at [the |](id:A) now");
        // the last of its words takes the link; a bracket its backslash
        assert_eq!(after("at [x](id:A)| now", BACK), "at | now");
        assert_eq!(after("at [pier](id:A)| now", EditKey::DeleteWordBack), "at | now");
        assert_eq!(after("[a\\]](id:A)|", BACK), "[a|](id:A)");
        assert_eq!(after("a|bc[de fg](id:A)", EditKey::DeleteWordForward), "a|[ fg](id:A)");
        // in the link it is letters, and once they are gone the rest of it
        assert_eq!(after("at [x|](id:A) now", BACK), "at [|](id:A) now");
        assert_eq!(after("at [|](id:A) now", BACK), "at | now");
        assert_eq!(after("[Waves](id:B) at [|](id:A) now", BACK), "[Waves](id:B) at | now", "beside one that is shut");
        // a selection goes as it is
        assert_eq!(after("^at [the pier](id:A)| now", BACK), "| now");
    }
}
