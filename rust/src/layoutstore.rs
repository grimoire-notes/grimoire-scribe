//! layoutstore.rs: where Custom layouts live (#493; docs/FORMAT.md, Page layouts): a page's `lout` chunk (its
//! layout and bindings), a notebook's layouts/ (content-keyed, write-once files and index.ini), how a page finds its
//! layout (cached), the owner's library in root/layouts/ (My layouts), the last layout used and the builder's
//! draft, Copy to notebook's hook, the raw zip's files and a new notebook started on a layout.

use crate::prelude::*;

pub const LYT_DIR: &str = "layouts";
pub const LYT_EXT: &str = ".layout";
pub const LYT_CHUNK_TAG: &[u8; 4] = b"lout";
pub const LYT_CHUNK_VERSION: u8 = 1;
pub const LYT_CHUNK_MAX: usize = 72 * 1024;
pub const LYT_LIBRARY_MAX: usize = 500;
pub const LYT_PER_NOTEBOOK_MAX: usize = 1_024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytChunk {
    pub id: u32,
    pub key: u64,
    pub doc: Vec<u8>,
    pub vars: Vec<u8>,
}

#[allow(unused_variables)]
pub fn lyt_chunk_get(tail: &[u8]) -> Option<LytChunk> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    None
}

#[allow(unused_variables)]
pub fn lyt_chunk_set(tail: &mut Vec<u8>, ch: &LytChunk) -> bool {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    false
}

#[allow(unused_variables)]
pub fn lyt_chunk_remove(tail: &mut Vec<u8>) {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
}

#[allow(unused_variables)]
pub fn lyt_of_page(p: &Page) -> Option<(std::sync::Arc<LytDoc>, LytVars)> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    None
}

/// a notebook's layout paper with no page (notebook.ini's paper, a card's fallback)
#[allow(unused_variables)]
pub fn lyt_of_paper(nb: &str, k: PaperKind) -> Option<std::sync::Arc<LytDoc>> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    None
}

/// content-keyed: the id of doc in nb's layouts/, written there when new. index.ini is a cache; the files are the
/// truth: an id is returned only for a file just verified byte for byte or just written; a line whose file is
/// missing is dropped at the next rewrite (its id free again)
#[allow(unused_variables)]
pub fn lyt_claim(nb: &str, doc: &LytDoc) -> Option<u32> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    Some(((lyt_key(doc) & 0xFF_FFFF) as u32).max(1))
}

/// the same in a notebook folder by path (a planner's work folder). Lane A shares one private claim helper among
/// lyt_claim, lyt_claim_in and lyt_copy_across (the last needs the paths it newly wrote)
#[allow(unused_variables)]
pub fn lyt_claim_in(nbdir: &str, doc: &LytDoc) -> Option<u32> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    Some(((lyt_key(doc) & 0xFF_FFFF) as u32).max(1))
}

#[allow(unused_variables)]
pub fn lyt_load(nb: &str, id: u32) -> Option<LytDoc> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    None
}

/// puts the layout on p: paper value and chunk; bindings kept unless `vars` is given. Pure: the caller saves.
#[allow(unused_variables)]
pub fn lyt_page_set(p: &mut Page, id: u32, role: i32, doc: &LytDoc, vars: Option<&LytVars>) -> bool {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    p.paper = paper_layout(role, id);
    true
}

/// page ids of nb, in notebook order, whose paper is a layout with this id: store_page_paper (the first 20 bytes;
/// a missing file counts as nb.paper) for each page. Complete here (lane A keeps it): All pages with this layout
/// (the editor) and a planner's relink start from it, and it never reads a page's strokes.
pub fn lyt_pages_using(nb: &NotebookInfo, id: u32) -> Vec<u32> {
    let mut out = Vec::new();
    for (i, &pid) in nb.page_ids.iter().enumerate() {
        let k = store_page_paper(nb, i as i32);
        if paper_is_layout(k) && paper_layout_id(k) == id {
            out.push(pid);
        }
    }
    out
}

/// a new notebook's first page and notebook.ini paper on doc (after store_create_oriented)
#[allow(unused_variables)]
pub fn lyt_start_notebook(nb: &mut NotebookInfo, doc: &LytDoc) -> i32 {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    store_start_on(nb, paper_layout(0, lyt_claim(nb.id.as_str(), doc).unwrap_or(1)))
}

/// what store_copy_pages_to does with a page after lyt_copy_across (3.4)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytCopy {
    /// write the source file's bytes as they are
    Unchanged,
    /// p was changed (value and/or chunk): serialize p (data = None); refused for a read-only page
    Changed,
    /// the copy cannot go on (the claim failed): bail
    Refuse,
}

/// store_copy_pages_to's hook: p (a page of src) is about to be written into dst. Resolves p's layout exactly as
/// lyt_of_page does (a chunk only when its id equals the value's), claims it in dst and points p at it; a layout page
/// that does not resolve becomes Blank with no chunk. Pushes the path of every layout file it newly wrote into dst to
/// `written` (the host removes them on a bail).
#[allow(unused_variables)]
pub fn lyt_copy_across(src: &NotebookInfo, dst: &NotebookInfo, p: &mut Page, written: &mut Vec<String>) -> LytCopy {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    LytCopy::Unchanged
}

/// whether a page tail holds only `lout` chunks this version reads (version 1, within caps): then it is no newer
/// data for compaction (bgwork_compact.rs holds_newer_data). False for an empty tail too (the caller checks that).
#[allow(unused_variables)]
pub fn lyt_tail_known(tail: &[u8]) -> bool {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    false
}

/// (relative name, bytes) of every file under the notebook folder's layouts/
#[allow(unused_variables)]
pub fn lyt_raw_files(nbdir: &str) -> Vec<(String, Vec<u8>)> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    vec![]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LytEntry {
    pub name: String,
    pub file: String,
    pub key: u64,
    pub bad: Option<LytErr>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytSaveErr {
    Name,
    Full,
    Exists,
    Write,
}

pub fn lyt_library_dir() -> String {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    format!("{}/{}", store_root(), LYT_DIR)
}

pub fn lyt_library_list() -> Vec<LytEntry> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    vec![]
}

#[allow(unused_variables)]
pub fn lyt_library_read(file: &str) -> Result<LytDoc, LytErr> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    Err(LytErr::Header)
}

#[allow(unused_variables)]
pub fn lyt_library_save(doc: &LytDoc, name: &str, replace: Option<&str>) -> Result<String, LytSaveErr> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    Err(LytSaveErr::Write)
}

#[allow(unused_variables)]
pub fn lyt_library_rename(file: &str, name: &str) -> Result<String, LytSaveErr> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    Err(LytSaveErr::Write)
}

#[allow(unused_variables)]
pub fn lyt_library_delete(file: &str) -> bool {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    false
}

pub fn lyt_last_get() -> Option<LytDoc> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    None
}

#[allow(unused_variables)]
pub fn lyt_last_set(doc: &LytDoc) {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
}

pub fn lyt_draft_get() -> Option<LytDoc> {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
    None
}

#[allow(unused_variables)]
pub fn lyt_draft_set(doc: Option<&LytDoc>) {
    // MERGE-ME(lane A): stub, replaced by layout-a-store
}
