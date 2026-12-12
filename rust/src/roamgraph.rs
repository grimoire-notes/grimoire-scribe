//! The notes as one more book of the Graph of all notebooks (Rust only, Grimacs, issue #492). Owned by lane L5.
//!
//! The Graph of all notebooks (graph_build_all) is built from one GraphBook per notebook. The notes' nodes join it
//! as one more book, `_roam` (an id store_make_id never makes: its ids are digits, `-` and hex), named "Notes",
//! made here from what the node index says (roam_graph): a page per node that links or is linked, its pid the
//! FNV-1a 32 of the node's id (salted in id order on a clash, 0 made 1, as graph.rs's all_key moves a taken key
//! on), its name the node's title. A node's links are its pages' links: to a node as `Page(pid)`, to a notebook's
//! page as `Other(notebook, page)`. A page's links to nodes go into its own notebook's book as
//! `Other("_roam", pid)`.
//!
//! All of it lives in memory only: libindex_graph adds the book and the pages' links as it builds the model, so
//! graph-index.ini (which older versions read: `n:_roam:p..` would be a broken link to them) and backlinks.ini
//! never see a note. Positions are kept in graph-all.ini as every notebook's are (`pos._roam.<pid>`). The Graph's
//! layout child is forked: it inherits this thread's roam state and calls the same libindex_graph, so it builds the
//! same book with nothing read from disk.
#![allow(dead_code)]

use crate::prelude::*;
use crate::roam::{RoamGraph, RoamGraphTo};
use std::cell::RefCell;

/// The notes' book id in the Graph of all notebooks.
pub const ROAM_BOOK: &str = "_roam";

/// The notes as the Graph of all notebooks sees them (roamgraph_build).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoamBook {
    /// `_roam`: its pages the nodes (in id order), their names the titles, its links the nodes' links
    pub book: GraphBook,
    /// the pages' links to nodes, each with its notebook: added to that notebook's book in memory, sorted
    pub page_links: Vec<(FixedStr<STORE_ID_LEN>, GraphLink)>,
    /// each page's node: (pid, id, label), sorted by pid
    pub notes: Vec<(u32, String, String)>,
}

thread_local! {
    // The last book's pids, ids and labels (roamgraph_book): what a dot of `_roam` is and opens.
    static MAP: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
}

#[cfg(any(test, feature = "sim"))]
thread_local! {
    // A graph given by a test or the sim (roamgraph_inject) in place of the index's, and how many were given.
    static INJECTED: RefCell<Option<RoamGraph>> = const { RefCell::new(None) };
    static INJECTED_GEN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    // (the tests force clashes on the first try: roamgraph_pids must resolve them)
    static PID_MASK: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) };
}

/// Whether a notebook id is the notes' book.
pub fn roamgraph_is_book(id: &str) -> bool {
    id == ROAM_BOOK
}

fn fnv1a(mut h: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

fn pid_of(id: &str, salt: u32) -> u32 {
    let mut h = fnv1a(0x811C_9DC5, id.as_bytes());
    #[cfg(test)]
    if salt == 0 {
        h &= PID_MASK.with(|m| m.get());
    }
    if salt > 0 {
        h = fnv1a(h, &salt.to_le_bytes());
    }
    h.max(1)
}

/// Each id's pid in the notes' book, in the order given: the FNV-1a 32 of the id, 0 made 1; an id whose pid an id
/// before it (in id order) took gets the FNV-1a of the id and the salt 1, then 2, and on, until one is free. The
/// same ids give the same pids, whatever their order.
pub fn roamgraph_pids(ids: &[&str]) -> Vec<u32> {
    let mut order: Vec<usize> = (0..ids.len()).collect();
    order.sort_by(|&a, &b| ids[a].as_bytes().cmp(ids[b].as_bytes()).then(a.cmp(&b)));
    let mut used: std::collections::HashSet<u32> = std::collections::HashSet::with_capacity(ids.len());
    let mut out = vec![0u32; ids.len()];
    for i in order {
        let mut salt = 0u32;
        out[i] = loop {
            let p = pid_of(ids[i], salt);
            if used.insert(p) {
                break p;
            }
            salt += 1;
        };
    }
    out
}

/// A note's dot's label: its title, or its id when the title is blank (never "Page %d").
pub fn roamgraph_label(title: &str, id: &str) -> String {
    let t = title.trim();
    if t.is_empty() { id.to_string() } else { t.to_string() }
}

/// The notes' island's name tag (and the anchors' group in one notebook's view).
pub fn roamgraph_name() -> &'static str {
    // TRANSLATORS: the Graph of all notebooks' name tag over the notes' dots (Grimacs's notes, as a notebook's name
    // tag names its pages; the labels' bold 34 px, at most 420 px), and the group of notes beside one notebook's Graph.
    tr("Notes")
}

/// A note's card in the Graph: its title marked as a note.
pub fn roamgraph_card(title: &str) -> String {
    // TRANSLATORS: the Graph's card for a note's dot (a note of Grimacs, not a notebook's page): its title, then that it
    // is a note (bold 40 px, the screen's width less 60 px).
    cformat!(tr("%s (note)"), title)
}

/// The link target a note's dot opens: `id:<ID>` when it fits a link's target (NAV_TARGET_LEN) and the id is
/// printable ASCII without spaces; None otherwise.
pub fn roamgraph_target(id: &str) -> Option<FixedStr<NAV_TARGET_LEN>> {
    let ok = !id.is_empty() && id.len() + 3 < NAV_TARGET_LEN && id.bytes().all(|b| (b'!'..=b'~').contains(&b));
    ok.then(|| FixedStr::from_str(&format!("id:{id}")))
}

/// The notes' book from a node graph: None when it has no node. Pure (the tests' and the sim's graphs go through
/// it as the index's does).
pub fn roamgraph_build(rg: &RoamGraph) -> Option<RoamBook> {
    if rg.nodes.is_empty() {
        return None;
    }
    let ids: Vec<&str> = rg.nodes.iter().map(|n| n.0.as_str()).collect();
    let pids = roamgraph_pids(&ids);
    let mut book = GraphBook { id: FixedStr::from_str(ROAM_BOOK), name: roamgraph_name().to_string(), ..GraphBook::default() };
    let mut by_id: Vec<usize> = (0..ids.len()).collect();
    by_id.sort_by(|&a, &b| ids[a].as_bytes().cmp(ids[b].as_bytes()).then(a.cmp(&b)));
    book.pages = by_id.iter().map(|&i| pids[i]).collect();
    let mut notes: Vec<(u32, String, String)> = Vec::with_capacity(ids.len());
    book.names = Vec::with_capacity(ids.len());
    for (k, n) in rg.nodes.iter().enumerate() {
        let label = roamgraph_label(&n.1, &n.0);
        book.names.push((pids[k], label.clone()));
        notes.push((pids[k], n.0.clone(), label));
    }
    notes.sort_unstable_by_key(|n| n.0);
    book.names.sort_by_key(|n| n.0);
    for (from, to) in &rg.links {
        let Some(&src) = pids.get(*from as usize) else { continue };
        let to = match to {
            RoamGraphTo::Node(j) => match pids.get(*j as usize) {
                Some(&p) => GraphTo::Page(p),
                None => continue,
            },
            RoamGraphTo::Page(nb, p) if *p != 0 && !nb.is_empty() && !roamgraph_is_book(nb.as_str()) => GraphTo::Other(*nb, *p),
            RoamGraphTo::Page(..) => continue,
        };
        book.links.push(GraphLink { src, to });
    }
    book.links.sort_unstable();
    book.links.dedup();
    let me = book.id;
    let mut page_links: Vec<(FixedStr<STORE_ID_LEN>, GraphLink)> = rg
        .page_links
        .iter()
        .filter(|(nb, p, _)| *p != 0 && !nb.is_empty() && !roamgraph_is_book(nb.as_str()))
        .filter_map(|(nb, p, j)| pids.get(*j as usize).map(|&pid| (*nb, GraphLink { src: *p, to: GraphTo::Other(me, pid) })))
        .collect();
    page_links.sort_unstable();
    page_links.dedup();
    Some(RoamBook { book, page_links, notes })
}

// The node graph the Graph shows: a test's or the sim's when one was given, else the index's.
fn source() -> RoamGraph {
    #[cfg(any(test, feature = "sim"))]
    if let Some(g) = INJECTED.with(|c| c.borrow().clone()) {
        return g;
    }
    #[cfg(feature = "sim")]
    if let Some(g) = sim_env_graph() {
        return g;
    }
    crate::roam::roam_graph()
}

/// The notes' book now (libindex_graph's), its pids kept for roamgraph_notes. `clash`: a real notebook has the id
/// `_roam`, so the notes are left out of the Graph (logged once).
pub fn roamgraph_book(clash: bool) -> Option<RoamBook> {
    let rb = if clash {
        static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            qlog!("roamgraph: a notebook has the id %s: the notes are left out of the Graph", ROAM_BOOK);
        }
        None
    } else {
        roamgraph_build(&source())
    };
    MAP.with(|m| *m.borrow_mut() = rb.as_ref().map_or_else(Vec::new, |b| b.notes.clone()));
    rb
}

/// The last notes' book's pages, their nodes' ids and labels, (pid, id, label) sorted by pid: what the Graph's dots
/// of `_roam` are and open.
pub fn roamgraph_notes() -> Vec<(u32, String, String)> {
    MAP.with(|m| m.borrow().clone())
}

/// The id of the node at pid in the last notes' book.
pub fn roamgraph_id_of(pid: u32) -> Option<String> {
    MAP.with(|m| {
        let m = m.borrow();
        m.binary_search_by_key(&pid, |n| n.0).ok().map(|k| m[k].1.clone())
    })
}

/// The node graph as it is now (the sim's or a test's in their place), for the anchors of one notebook's view.
pub fn roamgraph_graph() -> RoamGraph {
    source()
}

/// Moves on whenever the notes the Graph shows may have changed (the index's generation, or a graph given).
pub fn roamgraph_generation() -> u32 {
    let g = crate::roam::roam_generation();
    #[cfg(any(test, feature = "sim"))]
    let g = g.wrapping_add(INJECTED_GEN.with(|c| c.get()));
    g
}

/// A node graph for the tests and the sim in place of the index's (None: the index's again).
#[cfg(any(test, feature = "sim"))]
pub fn roamgraph_inject(g: Option<RoamGraph>) {
    INJECTED.with(|c| *c.borrow_mut() = g);
    INJECTED_GEN.with(|c| c.set(c.get().wrapping_add(1)));
}

/// The sim's node graph, GRIMOIRE_SIM_ROAM_GRAPH (read once): items joined by `;`, each `ID=Title` (a node; `_` in
/// the title is a space), `ID>ID` (a link between two nodes), `ID>NOTEBOOK:PAGE` (a node's link to a page) or
/// `NOTEBOOK:PAGE>ID` (a page's link to a node). None when it is not set.
#[cfg(feature = "sim")]
fn sim_env_graph() -> Option<RoamGraph> {
    thread_local! { static SIM: RefCell<Option<Option<RoamGraph>>> = const { RefCell::new(None) }; }
    SIM.with(|c| {
        c.borrow_mut()
            .get_or_insert_with(|| std::env::var("GRIMOIRE_SIM_ROAM_GRAPH").ok().map(|s| roamgraph_parse_spec(&s)))
            .clone()
    })
}

/// GRIMOIRE_SIM_ROAM_GRAPH's spec as a node graph (sim_env_graph); items that do not read are left out.
#[cfg(any(test, feature = "sim"))]
pub fn roamgraph_parse_spec(spec: &str) -> RoamGraph {
    let mut g = RoamGraph::default();
    let page = |s: &str| -> Option<(FixedStr<STORE_ID_LEN>, u32)> {
        let (nb, p) = s.split_once(':')?;
        (!nb.is_empty() && nb.len() < STORE_ID_LEN).then_some(())?;
        Some((FixedStr::from_str(nb), p.parse().ok()?))
    };
    for item in spec.split(';') {
        if let Some((id, title)) = item.split_once('=') {
            if !id.is_empty() {
                g.nodes.push((id.to_string(), title.replace('_', " ")));
            }
        }
    }
    let node = |g: &RoamGraph, id: &str| g.nodes.iter().position(|n| n.0 == id).map(|i| i as u32);
    for item in spec.split(';') {
        let Some((a, b)) = item.split_once('>') else { continue };
        match (node(&g, a), node(&g, b)) {
            (Some(i), Some(j)) => g.links.push((i, RoamGraphTo::Node(j))),
            (Some(i), None) => {
                if let Some((nb, p)) = page(b) {
                    g.links.push((i, RoamGraphTo::Page(nb, p)));
                }
            }
            (None, Some(j)) => {
                if let Some((nb, p)) = page(a) {
                    g.page_links.push((nb, p, j));
                }
            }
            (None, None) => {}
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph() -> RoamGraph {
        roamgraph_parse_spec("A1=Waves;B2=Standing_waves;C3=;A1>B2;B2>A1;A1>nb1:3;nb2:5>C3;C3>gone:1")
    }

    // The pids: each id's FNV-1a, whatever order the ids come in; never 0.
    #[test]
    fn pids_are_the_ids_hashes_in_any_order() {
        let ids = ["A1", "B2", "C3"];
        let p = roamgraph_pids(&ids);
        assert_eq!(p[0], fnv1a(0x811C_9DC5, b"A1"));
        assert_eq!(p[1], fnv1a(0x811C_9DC5, b"B2"));
        let mut rev = roamgraph_pids(&["C3", "B2", "A1"]);
        rev.reverse();
        assert_eq!(p, rev);
        assert!(p.iter().all(|&x| x != 0));
    }

    // A clash: the id first in id order keeps its pid, the next ones are salted, whatever order they come in, and a
    // hash of 0 is 1.
    #[test]
    fn a_clash_is_salted_in_id_order() {
        PID_MASK.with(|m| m.set(0));
        let p = roamgraph_pids(&["B", "A", "C"]);
        let q = roamgraph_pids(&["C", "B", "A"]);
        PID_MASK.with(|m| m.set(u32::MAX));
        assert_eq!(p[1], 1, "A, first in id order: 0 made 1");
        assert_eq!(p[0], pid_of("B", 1));
        assert_eq!(p[2], pid_of("C", 1));
        assert_eq!((q[2], q[1], q[0]), (p[1], p[0], p[2]));
        let mut all = p.clone();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 3);
    }

    // The book: a page per node in id order, named by title (the id for a blank one), the nodes' links as Page and
    // Other links, the pages' links to nodes apart; a graph with no node is no book.
    #[test]
    fn the_book_has_the_nodes_and_their_links() {
        i18n_set("en");
        assert_eq!(roamgraph_build(&RoamGraph::default()), None);
        let rb = roamgraph_build(&graph()).unwrap();
        let p = roamgraph_pids(&["A1", "B2", "C3"]);
        assert_eq!(rb.book.id.as_str(), ROAM_BOOK);
        assert_eq!(rb.book.name, "Notes");
        assert_eq!(rb.book.pages, p);
        let mut names = vec![(p[0], "Waves".to_string()), (p[1], "Standing waves".to_string()), (p[2], "C3".to_string())];
        names.sort();
        assert_eq!(rb.book.names, names);
        let nb = |s: &str| FixedStr::<STORE_ID_LEN>::from_str(s);
        let mut links = vec![
            GraphLink { src: p[0], to: GraphTo::Page(p[1]) },
            GraphLink { src: p[1], to: GraphTo::Page(p[0]) },
            GraphLink { src: p[0], to: GraphTo::Other(nb("nb1"), 3) },
            GraphLink { src: p[2], to: GraphTo::Other(nb("gone"), 1) },
        ];
        links.sort();
        assert_eq!(rb.book.links, links);
        assert_eq!(rb.page_links, vec![(nb("nb2"), GraphLink { src: 5, to: GraphTo::Other(nb(ROAM_BOOK), p[2]) })]);
        let s = |x: &str| x.to_string();
        let mut notes = vec![(p[0], s("A1"), s("Waves")), (p[1], s("B2"), s("Standing waves")), (p[2], s("C3"), s("C3"))];
        notes.sort();
        assert_eq!(rb.notes, notes);
        // (the same graph twice: the same book, what the Graph's forked layout child relies on)
        assert_eq!(roamgraph_build(&graph()), Some(rb));
    }

    // The map from pid to id follows the last book; a clash with a real notebook `_roam` leaves the notes out.
    #[test]
    fn the_map_follows_the_last_book_and_a_clash_leaves_it_out() {
        roamgraph_inject(Some(graph()));
        let g0 = roamgraph_generation();
        let rb = roamgraph_book(false).unwrap();
        let pa = rb.notes.iter().find(|n| n.1 == "A1").unwrap().0;
        assert_eq!(roamgraph_id_of(pa).as_deref(), Some("A1"));
        assert_eq!(roamgraph_notes(), rb.notes);
        assert_eq!(roamgraph_book(true), None);
        assert_eq!(roamgraph_id_of(pa), None);
        roamgraph_inject(None);
        assert_ne!(roamgraph_generation(), g0);
    }

    // Labels: the title, the id for a blank one; the card marks a note; the target fits a link's.
    #[test]
    fn labels_cards_and_targets() {
        i18n_set("en");
        assert_eq!(roamgraph_label("  Waves ", "X"), "Waves");
        assert_eq!(roamgraph_label(" ", "X"), "X");
        assert_eq!(roamgraph_card("Waves"), "Waves (note)");
        assert_eq!(roamgraph_name(), "Notes");
        let uuid = "F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9";
        assert_eq!(roamgraph_target(uuid).unwrap().as_str(), format!("id:{uuid}"));
        assert_eq!(roamgraph_target(&"x".repeat(60)).unwrap().len(), 63);
        assert!(roamgraph_target(&"x".repeat(61)).is_none());
        assert!(roamgraph_target("has space").is_none());
        assert!(roamgraph_target("").is_none());
    }
}
