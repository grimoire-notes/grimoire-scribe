//! The way back along followed links between text notes, notebook pages and Grimacs (Rust only, issue #405).
//!
//! A link followed from one of these screens to another gives the new one the place it left: a text note its caret and
//! the line at its top, a page its view and its own ways back, Grimacs the buffer it showed. Each place holds the one
//! before it, so Back walks them one at a time, the newest first, each as it was left. A place whose note or page is gone
//! by then is passed over without a word. A screen opened any other way (from the Library, Files, All apps) has no such
//! place, and what was there is forgotten; nothing of it is written, so a new start has none either.

use crate::editor::NotebookBack;
use crate::fsview::StoragePath;
use crate::grimacs::GrimacsFrom;
use crate::prelude::*;

/// The most places kept, the oldest forgotten first.
pub const WAY_MAX: usize = 16;

/// A text note as a link in it left it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotePlace {
    /// its file, the folder Files listed it in (its own Back), and whether Files writes there
    pub path: String,
    pub folder: Option<StoragePath>,
    pub writable: bool,
    /// the caret and the selection's other end, and where the first line shown starts
    pub caret: usize,
    pub anchor: usize,
    pub top: usize,
}

/// Grimacs as a link to a notebook's page left it: where its own Back goes, and the buffer in front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GrimacsPlace {
    pub from: GrimacsFrom,
    pub buffer: String,
}

/// What opened the notebook in the editor, where Back goes with no page before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PageFrom {
    /// the Library, or anything else with no way back of its own
    #[default]
    Library,
    /// the Graph the Library shows (2.0.0-beta.2)
    Graph,
    Grimacs(Box<GrimacsPlace>),
    Note(Box<NotePlace>),
}

/// A notebook page as a link to a note left it, for when the editor has gone on to another notebook meanwhile: its view,
/// the notebooks before it, and what opened the first of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageWay {
    pub at: NotebookBack,
    pub books: Vec<NotebookBack>,
    pub from: PageFrom,
}

impl PageFrom {
    /// The places past the first `room` forgotten.
    pub fn cut(&mut self, room: usize) {
        match self {
            PageFrom::Library | PageFrom::Graph => {}
            _ if room == 0 => *self = PageFrom::Library,
            PageFrom::Grimacs(p) => p.from.cut(room - 1),
            PageFrom::Note(_) => {}
        }
    }
}

impl GrimacsFrom {
    /// The same for what is before Grimacs.
    pub fn cut(&mut self, room: usize) {
        match self {
            GrimacsFrom::Page { .. } | GrimacsFrom::Note(_) if room == 0 => *self = GrimacsFrom::Library,
            GrimacsFrom::Page { way: Some(w), .. } => w.from.cut(room - 1),
            _ => {}
        }
    }
}

/// Whether notebook `id` is there with page `pid` in it.
pub fn page_there(id: &str, pid: u32) -> bool {
    let mut nb = NotebookInfo::default();
    store_load_info(id, &mut nb) == 0 && nb.page_ids.contains(&pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(pid: u32, from: PageFrom) -> GrimacsFrom {
        GrimacsFrom::Page { nb: FixedStr::from_str("nb1"), pid, way: Some(Box::new(PageWay { from, ..Default::default() })) }
    }

    fn depth(f: &PageFrom) -> usize {
        match f {
            PageFrom::Library | PageFrom::Graph => 0,
            PageFrom::Note(_) => 1,
            PageFrom::Grimacs(p) => 1 + match &p.from {
                GrimacsFrom::Page { way: Some(w), .. } => 1 + depth(&w.from),
                GrimacsFrom::Page { .. } | GrimacsFrom::Note(_) => 1,
                _ => 0,
            },
        }
    }

    #[test]
    fn the_oldest_places_are_forgotten_first() {
        let mut f = PageFrom::Note(Box::new(NotePlace { path: "a.md".into(), ..Default::default() }));
        for pid in 1..=20 {
            f = PageFrom::Grimacs(Box::new(GrimacsPlace { from: page(pid, f), buffer: format!("{pid}.org") }));
            f.cut(WAY_MAX);
            assert_eq!(depth(&f), (2 * pid as usize + 1).min(WAY_MAX), "{pid}");
        }
        // the newest are the ones kept
        assert!(matches!(&f, PageFrom::Grimacs(p) if p.buffer == "20.org" && matches!(p.from, GrimacsFrom::Page { pid: 20, .. })));
        let mut g = GrimacsFrom::Note(Box::default());
        g.cut(1);
        assert_eq!(g, GrimacsFrom::Note(Box::default()));
        g.cut(0);
        assert_eq!(g, GrimacsFrom::Library);
    }
}
