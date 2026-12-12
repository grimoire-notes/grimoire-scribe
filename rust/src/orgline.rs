//! Org lines (Rust only, Grimacs, issue #492): the Org dialect's line classifier and edit helpers, beside
//! notemd.rs. Owned by lane L1, which fills them; until then the helpers Grimacs calls find nothing.
#![allow(dead_code)]

use crate::textview::TextEdit;

/// The heading holding byte `at` (the nearest heading line at or above it): its line start and level. None above
/// the first heading.
pub fn org_heading_at(text: &str, at: usize) -> Option<(usize, u8)> {
    let _ = (text, at);
    None
}

/// M-RET (org-meta-return): on a heading line or in its body, a new heading of the same level after the current
/// line's subtree start line; on a list item, a new item; elsewhere a new top-level heading. The edits and the
/// caret after them.
pub fn org_meta_return(text: &str, caret: usize) -> (Vec<TextEdit>, usize) {
    let _ = text;
    (vec![], caret)
}

/// M-Left (`out`) / M-Right: a heading promoted or demoted one star, a list item outdented or indented two
/// spaces. Empty when the caret is on neither (the caller then moves by word).
pub fn org_shift_level(text: &str, caret: usize, out: bool) -> Vec<TextEdit> {
    let _ = (text, caret, out);
    vec![]
}
