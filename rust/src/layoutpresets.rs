//! layoutpresets.rs: the Custom layouts Grimoire comes with (#493): general ones to start from, and one for each
//! kind of planner page, each as `grimoire-layout 1` text, with its captions and headings translated when it is
//! baked.

use crate::prelude::*;

#[derive(Clone, Copy, Debug)]
pub struct LytPreset {
    pub id: &'static str,
    /// msgid, context "layout preset"
    pub label: &'static str,
    /// the planner page kind it is made for ("day", "week", ...), None for general presets
    pub planner: Option<&'static str>,
    pub text: &'static str,
}

pub fn lyt_presets() -> &'static [LytPreset] {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    &[]
}

/// parsed, names baked in the language in use
#[allow(unused_variables)]
pub fn lyt_preset(id: &str) -> Option<LytDoc> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    Some(lyt_new("paper"))
}
