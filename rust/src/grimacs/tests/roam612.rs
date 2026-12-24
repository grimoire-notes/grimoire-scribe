//! #612's screen tests: the *org-roam* buffer (grimacsroambuf.rs) and org-roam's commands (grimacsroamedit.rs),
//! driven as grimacs.rs's own tests drive Grimacs (a module of its tests: front, key, typ, probe, find_file).

use super::*;

const BEE: &str = ":PROPERTIES:\n:ID:       B\n:ROAM_REFS: https://example.org/bee\n:END:\n#+title: Bee\nBee text.\n";
const ALPHA: &str = ":PROPERTIES:\n:ID:       A\n:END:\n#+title: Alpha\n* Top\nSee [[id:B][Bee]] here.\n* Second\nAgain [[id:B][the bee]].\n";
const CEE: &str = ":PROPERTIES:\n:ID:       C\n:END:\n#+title: Cee\nVisit https://example.org/bee now.\n";
const DEE: &str = ":PROPERTIES:\n:ID:       D\n:END:\n#+title: Dee\nNothing.\nA bee in the garden, [the bee], [[id:C][a bee]] and bees.\n";

/// Grimacs in front over `files` (an init file when `init`), the index brought up to date.
fn roam_front(tag: &str, init: Option<&str>, files: &[(&str, &str)]) -> (App, std::path::PathBuf) {
    let (a, r) = match init {
        Some(i) => front_init(tag, i, files),
        None => front(tag, files),
    };
    assert!(crate::roam::roam_sync_now(30_000));
    (a, r)
}

/// C-c n l.
fn roam_buffer(a: &mut App) {
    key(a, 46, C);
    key(a, 49, 0);
    key(a, 38, 0);
}

/// The *org-roam* buffer's text as it is now (no probe: a probe builds it whole first).
fn raw_text(a: &mut App) -> String {
    cur(a).doc.buf.text().to_string()
}

/// A tap at (x, y): a finger down and up again in place.
fn tap_at(a: &mut App, x: f32, y: f32) {
    for type_ in [InType::TouchDown, InType::TouchUp] {
        let ev = InEvent { type_, x, y, ..Default::default() };
        grimacs_event(a, &ev);
    }
}

/// Visual line `n`'s place on the screen (its start).
fn line_point(a: &App, n: usize) -> (f32, f32) {
    grimacs_control_point(a, &format!("line.{n}")).unwrap()
}

/// #612: C-c n l shows org-roam's sections as org-roam-mode draws them (the title's line first): "Backlinks (2)",
/// each entry its source's link and outline path, its preview and a blank line, a blank line after the section,
/// then "Reflinks (1)"; RET visits what the section at point is: a preview the place of its link in the source, a
/// heading its node; a section's heading has nothing to visit (org-roam's user-error); `g` builds it again.
#[test]
fn the_roam_buffer_is_org_roams_and_ret_visits_by_section() {
    let (mut a, _r) = roam_front("rb-text", None, &[("b.org", BEE), ("a.org", ALPHA), ("c.org", CEE)]);
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    assert_eq!(probe(&mut a, "buffer"), "*org-roam*");
    let want = "Bee\n\nBacklinks (2)\n[[id:A][Alpha]] (Top)\nSee [[id:B][Bee]] here.\n\n[[id:A][Alpha]] (Second)\nAgain [[id:B][the bee]].\n\n\n\
Reflinks (1)\n[[id:C][Cee]] (Top)\nVisit https://example.org/bee now.\n\n\n";
    let text = raw_text(&mut a);
    assert_eq!(text, want);
    assert_eq!(crate::roam::roam_backlinks_text("B").as_deref(), Some(want), "the same text built whole");
    // RET on a preview: the source at the link
    let see = text.find("See [[").unwrap();
    cur(&mut a).doc.buf.set_caret(see + 6, false);
    key(&mut a, RET, 0);
    assert_eq!(probe(&mut a, "buffer"), "a.org");
    assert_eq!(probe(&mut a, "caret"), ALPHA.find("[[id:B][Bee]]").unwrap().to_string());
    // RET on the second entry's heading: its node
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    let second = text.find("[[id:A][Alpha]] (Second)").unwrap();
    cur(&mut a).doc.buf.set_caret(second + 20, false);
    key(&mut a, RET, 0);
    assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "caret")), ("a.org".to_string(), "0".to_string()), "node A at its start");
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    cur(&mut a).doc.buf.set_caret(text.find("Reflinks").unwrap(), false);
    key(&mut a, RET, 0);
    assert_eq!(probe(&mut a, "echo"), "There is no thing at point that could be visited");
    assert_eq!(probe(&mut a, "buffer"), "*org-roam*");
    // g: built again, point at the start
    key(&mut a, 34, 0);
    assert_eq!((probe(&mut a, "text").replace("\\n", "\n"), probe(&mut a, "caret")), (want.to_string(), "0".to_string()));
}

/// #612: the sections fold as magit-section's: TAB on a heading hides its body (the dots after it, the view's
/// lines fewer, only the rows that changed drawn again) and shows it again; n and p go from section to section
/// (into previews too), ^ to the parent, M-n and M-p to siblings; 1-4 show the sections around point to that
/// level, M-1-M-4 all of them; <backtab> and C-c TAB cycle as magit-section-cycle-global and -cycle do.
#[test]
fn the_roam_buffer_folds_and_moves_as_magit_sections() {
    let (mut a, _r) = roam_front("rb-fold", None, &[("b.org", BEE), ("a.org", ALPHA), ("c.org", CEE)]);
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    let text = probe(&mut a, "text").replace("\\n", "\n");
    let at = |s: &str| text.find(s).unwrap().to_string();
    let lines = probe(&mut a, "lines").parse::<usize>().unwrap();
    // n: the first section, its first entry, the entry's preview, the next entry; p back into the first's preview
    let moves = [("n", "Backlinks (2)"), ("n", "[[id:A][Alpha]] (Top)"), ("n", "See [["), ("n", "[[id:A][Alpha]] (Second)"), ("p", "See [[")];
    for (k, want) in moves {
        typ(&mut a, k);
        assert_eq!(probe(&mut a, "caret"), at(want), "{k} to {want}");
    }
    key(&mut a, 7, S);
    assert_eq!(probe(&mut a, "caret"), at("[[id:A][Alpha]] (Top)"), "^ to the preview's entry");
    key(&mut a, 49, M);
    assert_eq!(probe(&mut a, "caret"), at("[[id:A][Alpha]] (Second)"), "M-n to the next entry");
    key(&mut a, 25, M);
    assert_eq!(probe(&mut a, "caret"), at("[[id:A][Alpha]] (Top)"), "M-p back");
    // TAB on the section's heading: folded, only rows redrawn
    key(&mut a, 7, S);
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"));
    let r0 = st(&mut a).redraws;
    key(&mut a, 15, 0);
    assert_eq!(st(&mut a).redraws, r0, "a fold redraws the rows that changed, not the screen");
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"));
    assert_eq!(probe(&mut a, "line.3"), "Reflinks (1)");
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines - 7);
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines);
    // 2 on the section's heading: its entries folded, the section shown
    typ(&mut a, "2");
    assert_eq!(probe(&mut a, "line.3.seen"), format!("Alpha (Top){FOLD_DOTS}"));
    assert_eq!(probe(&mut a, "line.4.seen"), format!("Alpha (Second){FOLD_DOTS}"));
    // 1 from an entry: its section folded, point to the section's heading
    typ(&mut a, "n");
    typ(&mut a, "1");
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"));
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"));
    // M-4: everything shown
    key(&mut a, 5, M);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines);
    // <backtab>: every section folded; again: shown (magit-section-cycle-global)
    key(&mut a, 15, S);
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"));
    assert_eq!(probe(&mut a, "line.3.seen"), format!("Reflinks (1){FOLD_DOTS}"));
    key(&mut a, 15, S);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines);
    // C-c TAB on a section: its entries' headings (magit-section-cycle), then all, then folded
    key(&mut a, 46, C);
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"), "shown and nothing hidden: hidden");
    key(&mut a, 46, C);
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "line.3.seen"), format!("Alpha (Top){FOLD_DOTS}"), "hidden: shown with its children folded");
    key(&mut a, 46, C);
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines, "then all of it");
    // TAB on the title: magit's user-error
    cur(&mut a).doc.buf.set_caret(0, false);
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "echo"), "Cannot hide root section");
    // > and < (special-mode-map's, magit-section-mode-map's parent): the buffer's end and start
    key(&mut a, 52, S);
    assert_eq!(probe(&mut a, "caret"), text.len().to_string(), ">: end-of-buffer");
    key(&mut a, 51, S);
    assert_eq!(probe(&mut a, "caret"), "0", "<: beginning-of-buffer");
}

/// The *org-roam* buffer in evil mode over b.org's backlinks, its text, and a place in it by what starts there.
fn roam_evil(tag: &str, init: &str) -> (App, std::path::PathBuf, String) {
    let (mut a, r) = roam_front(tag, Some(init), &[("b.org", BEE), ("a.org", ALPHA), ("c.org", CEE)]);
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    let text = probe(&mut a, "text").replace("\\n", "\n");
    (a, r, text)
}

/// The caret put where `s` starts in the text.
fn caret_to(a: &mut App, text: &str, s: &str) {
    cur(a).doc.buf.set_caret(text.find(s).unwrap(), false);
}

/// #612: in evil mode (Evil alone, no evil-collection) the *org-roam* buffer's keys are looked up as Emacs looks
/// them up there. On an entry or a preview the map magit-section puts on the text (org-roam-node-map,
/// org-roam-preview-map) is above evil's states: TAB folds, n and p go from section to section, 1 shows level 1, g
/// builds it again, RET visits, q leaves; a key it leaves free, j, is evil's. On a section's heading (no map of
/// its own) evil's keys win: TAB folds nothing, RET is evil-ret, n searches again, 1 is a count, q is
/// evil-record-macro; keys evil leaves free are org-roam-mode-map's: M-n, C-TAB, <backtab>. evil-collection's keys
/// (C-j, gh, gr) are none of these.
#[test]
fn the_roam_buffer_in_evil_mode_is_looked_up_as_emacs_does() {
    let (mut a, _r, text) = roam_evil("rb-evil", "(evil-mode 1)\n");
    let at = |s: &str| text.find(s).unwrap().to_string();
    let lines = probe(&mut a, "lines").parse::<usize>().unwrap();
    // an entry's line: org-roam-node-map's keys
    caret_to(&mut a, &text, "[[id:A][Alpha]] (Top)");
    typ(&mut a, "n");
    assert_eq!(probe(&mut a, "caret"), at("See [["), "n: magit-section-forward, into the preview");
    typ(&mut a, "p");
    assert_eq!(probe(&mut a, "caret"), at("[[id:A][Alpha]] (Top)"), "p: back");
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "line.3.seen"), format!("Alpha (Top){FOLD_DOTS}"), "TAB folds the entry");
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines);
    typ(&mut a, "j");
    assert_eq!(probe(&mut a, "caret"), at("See [["), "j: evil's, the next line");
    key(&mut a, 52, S);
    assert_eq!(probe(&mut a, "caret"), text.len().to_string(), "> on a preview: end-of-buffer, not evil-shift-right");
    caret_to(&mut a, &text, "See [[");
    typ(&mut a, "1");
    assert_eq!((probe(&mut a, "caret"), probe(&mut a, "line.2.seen")), (at("Backlinks (2)"), format!("Backlinks (2){FOLD_DOTS}")), "1 on a preview: show-level-1");
    key(&mut a, 5, M);
    caret_to(&mut a, &text, "[[id:A][Alpha]] (Second)");
    typ(&mut a, "g");
    assert_eq!(probe(&mut a, "caret"), "0", "g: revert-buffer (org-roam-buffer-refresh), never evil's prefix");
    // the heading of a section: evil's keys, then org-roam-mode-map's for the keys evil leaves free
    caret_to(&mut a, &text, "Backlinks (2)");
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines, "TAB is evil's C-i (evil-want-C-i-jump): no fold");
    typ(&mut a, "n");
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"), "n is evil-search-next");
    typ(&mut a, "1j");
    assert_eq!((probe(&mut a, "caret"), probe(&mut a, "lines")), (at("[[id:A][Alpha]] (Top)"), lines.to_string()), "1 is a count");
    caret_to(&mut a, &text, "Backlinks (2)");
    key(&mut a, RET, 0);
    assert_eq!(probe(&mut a, "caret"), at("[[id:A][Alpha]] (Top)"), "RET is evil-ret");
    assert_eq!(probe(&mut a, "buffer"), "*org-roam*");
    caret_to(&mut a, &text, "Backlinks (2)");
    key(&mut a, 36, C);
    typ(&mut a, "gh");
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"), "C-j and gh: evil-collection's, not here");
    key(&mut a, 49, M);
    assert_eq!(probe(&mut a, "caret"), at("Reflinks (1)"), "M-n: magit-section-forward-sibling");
    key(&mut a, 15, S);
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"), "<backtab>: magit-section-cycle-global");
    assert_eq!(probe(&mut a, "line.3.seen"), format!("Reflinks (1){FOLD_DOTS}"));
    key(&mut a, 5, M);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines, "M-4: magit-section-show-level-4-all");
    key(&mut a, 15, C);
    assert_eq!(probe(&mut a, "line.10.seen"), format!("Reflinks (1){FOLD_DOTS}"), "C-TAB: magit-section-cycle");
    key(&mut a, 5, M);
    // a preview's line: RET visits the place of the link; q leaves the buffer
    caret_to(&mut a, &text, "Visit");
    key(&mut a, RET, 0);
    assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "caret")), ("c.org".to_string(), CEE.find("https").unwrap().to_string()));
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    caret_to(&mut a, &text, "Again");
    typ(&mut a, "q");
    assert_ne!(probe(&mut a, "buffer"), "*org-roam*", "q: quit-window");
    // a section's heading: q is evil's (evil-record-macro), the buffer stays
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    caret_to(&mut a, &text, "Reflinks (1)");
    typ(&mut a, "q");
    assert_eq!(probe(&mut a, "buffer"), "*org-roam*", "q on a heading: evil's");
}

/// #612: with `(evil-collection-init)` evil-collection's magit-section and org-roam keys are there in normal
/// state, under the map an entry or a preview puts on its text and over evil's own. On a section's heading TAB
/// folds, 1 shows level 1, C-j and C-k go to the next and previous section, gj and gk, ]] and [[ to the siblings,
/// gh to the parent, gr builds it again, RET is org-roam-buffer-visit-thing; n is still evil's. On an entry n and g
/// are the entry's map's (g builds it again, no gj there) and C-j evil-collection's. With
/// evil-collection-magit-section-use-z-for-folds, za, zc, zo and z1 fold; without unimpaired `]` and `[` alone.
#[test]
fn the_roam_buffer_with_evil_collection() {
    let (mut a, _r, text) = roam_evil("rb-evc", "(evil-mode 1)\n(use-package evil-collection\n  :after evil\n  :config (evil-collection-init))\n");
    let at = |s: &str| text.find(s).unwrap().to_string();
    let lines = probe(&mut a, "lines").parse::<usize>().unwrap();
    caret_to(&mut a, &text, "Backlinks (2)");
    key(&mut a, 15, 0);
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"), "TAB: magit-section-toggle");
    key(&mut a, 15, 0);
    typ(&mut a, "n");
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"), "n: evil's still");
    typ(&mut a, "2");
    assert_eq!(probe(&mut a, "line.3.seen"), format!("Alpha (Top){FOLD_DOTS}"), "2: show-level-2, no count");
    key(&mut a, 5, M);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines);
    key(&mut a, 36, C);
    assert_eq!(probe(&mut a, "caret"), at("[[id:A][Alpha]] (Top)"), "C-j: magit-section-forward");
    key(&mut a, 37, C);
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"), "C-k: magit-section-backward");
    typ(&mut a, "gj");
    assert_eq!(probe(&mut a, "caret"), at("Reflinks (1)"), "gj: the next sibling");
    typ(&mut a, "gk");
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"), "gk: the previous one");
    key(&mut a, 27, 0);
    key(&mut a, 27, 0);
    assert_eq!(probe(&mut a, "caret"), at("Reflinks (1)"), "]]: the next sibling (unimpaired)");
    key(&mut a, 26, 0);
    key(&mut a, 26, 0);
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"), "[[");
    typ(&mut a, "gh");
    assert_eq!(probe(&mut a, "caret"), "0", "gh: magit-section-up, to the root");
    caret_to(&mut a, &text, "Backlinks (2)");
    key(&mut a, RET, 0);
    assert_eq!(probe(&mut a, "echo"), "There is no thing at point that could be visited", "RET: org-roam-buffer-visit-thing");
    typ(&mut a, "gr");
    assert_eq!(probe(&mut a, "caret"), "0", "gr: org-roam-buffer-refresh");
    // on an entry: its map first, evil-collection's for what it leaves free
    caret_to(&mut a, &text, "[[id:A][Alpha]] (Top)");
    typ(&mut a, "n");
    assert_eq!(probe(&mut a, "caret"), at("See [["), "n: the entry's map");
    key(&mut a, 36, C);
    assert_eq!(probe(&mut a, "caret"), at("[[id:A][Alpha]] (Second)"), "C-j");
    typ(&mut a, "gj");
    assert_eq!(probe(&mut a, "caret"), (text.find('\n').unwrap() + 1).to_string(), "g on an entry: built again, point at the start; then j is evil's");
    caret_to(&mut a, &text, "Backlinks (2)");
    typ(&mut a, "q");
    assert_eq!(probe(&mut a, "buffer"), "*org-roam*", "q on a heading: evil's (evil-collection binds no q here)");
    // evil-collection's two variables
    let init = "(evil-mode 1)\n(setq evil-collection-magit-section-use-z-for-folds t evil-collection-want-unimpaired-p nil)\n(evil-collection-init '(magit-section))\n";
    let (mut a, _r, text) = roam_evil("rb-evc-z", init);
    let at = |s: &str| text.find(s).unwrap().to_string();
    caret_to(&mut a, &text, "Backlinks (2)");
    typ(&mut a, "za");
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"), "za: magit-section-toggle");
    typ(&mut a, "zo");
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines, "zo: magit-section-show");
    typ(&mut a, "zc");
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"), "zc: magit-section-hide");
    typ(&mut a, "zO");
    typ(&mut a, "zC");
    assert_eq!(probe(&mut a, "line.3.seen"), format!("Alpha (Top){FOLD_DOTS}"), "zO then zC: the children hidden");
    typ(&mut a, "z4");
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines, "z4: every level shown");
    key(&mut a, 27, 0);
    assert_eq!(probe(&mut a, "caret"), at("Reflinks (1)"), "]: the next sibling");
    key(&mut a, 26, 0);
    assert_eq!(probe(&mut a, "caret"), at("Backlinks (2)"), "[");
    key(&mut a, RET, 0);
    assert_eq!(probe(&mut a, "caret"), at("[[id:A][Alpha]] (Top)"), "org-roam's keys not turned on: RET is evil-ret");
}

/// #612: a tap on a preview visits the place of its link in the source (a link in the preview too); a tap on a
/// section's heading folds it, and again shows it; a tap on an entry's link visits its node.
#[test]
fn a_tap_in_the_roam_buffer_visits_or_folds() {
    let (mut a, _r) = roam_front("rb-tap", None, &[("b.org", BEE), ("a.org", ALPHA), ("c.org", CEE)]);
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    let lines = probe(&mut a, "lines").parse::<usize>().unwrap();
    let (x, y) = line_point(&a, 2);
    tap_at(&mut a, x + 40.0, y);
    assert_eq!(probe(&mut a, "line.2.seen"), format!("Backlinks (2){FOLD_DOTS}"), "the heading folded");
    tap_at(&mut a, x + 40.0, y);
    assert_eq!(probe(&mut a, "lines").parse::<usize>().unwrap(), lines);
    let (x, y) = line_point(&a, 7);
    tap_at(&mut a, x + 20.0, y);
    assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "caret")), ("a.org".to_string(), ALPHA.find("[[id:B][the bee]]").unwrap().to_string()));
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    let (x, y) = line_point(&a, 11);
    tap_at(&mut a, x + 20.0, y);
    assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "caret")), ("c.org".to_string(), "0".to_string()), "the entry's link: its node");
}

/// #612: with org-roam-unlinked-references-section in the init file's org-roam-mode-sections, the section shows
/// "Searching..." until idle steps have looked through the notes, then each line naming the node's title or alias
/// as a whole word, any case (`name:row:col line`), outside brackets and links and outside the node's own file; RET
/// visits the place. Without it, there is no such section.
#[test]
fn unlinked_references_are_searched_on_idle_steps() {
    let files = [("b.org", BEE), ("a.org", ALPHA), ("c.org", CEE), ("d.org", DEE)];
    let (mut a, _r) = roam_front("rb-unl", Some("(add-to-list 'org-roam-mode-sections #'org-roam-unlinked-references-section t)\n"), &files);
    assert_eq!(probe(&mut a, "init.errors"), "0");
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    let text = probe(&mut a, "text").replace("\\n", "\n");
    assert!(text.ends_with("\n\nUnlinked References:\nSearching...\n\n"), "{text}");
    let mut steps = 0;
    while crate::grimacsroambuf::step(&mut a) {
        steps += 1;
        assert!(steps < 100);
    }
    let text = probe(&mut a, "text").replace("\\n", "\n");
    let col = CEE.lines().nth(4).unwrap().find("bee").unwrap() + 1;
    let want = format!("\n\nUnlinked References (2)\nc:5:{col} Visit https://example.org/bee now.\nd:6:3 A bee in the garden, [the bee], [[id:C][a bee]] and bees.\n\n");
    assert!(text.ends_with(&want), "{text}");
    cur(&mut a).doc.buf.set_caret(text.find("d:6:3").unwrap(), false);
    key(&mut a, RET, 0);
    assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "caret")), ("d.org".to_string(), DEE.find("bee in").unwrap().to_string()));
    let (mut a, _r) = roam_front("rb-unl-off", None, &files);
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    assert!(!probe(&mut a, "text").contains("Unlinked"));
}

/// #612: the first showing of a node many notes link builds what the screen holds; idle steps put the rest after
/// it, and any key first builds what is left at once; whole, it is the text built in one go.
#[test]
fn the_first_showing_builds_what_the_screen_holds() {
    let mut files: Vec<(String, String)> = vec![("b.org".into(), BEE.into())];
    for k in 0..40 {
        files.push((format!("n{k:02}.org"), format!(":PROPERTIES:\n:ID:       N{k}\n:END:\n#+title: Note {k:02}\nOne line,\nanother [[id:B][Bee]],\na third.\n")));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let (mut a, _r) = roam_front("rb-first", None, &files);
    let whole = crate::roam::roam_backlinks_text("B").unwrap();
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    let first = raw_text(&mut a);
    assert!(first.len() < whole.len() && whole.starts_with(&first), "a part first: {} of {}", first.len(), whole.len());
    assert!(first.lines().count() > 20, "more than the screen holds");
    let mut steps = 0;
    while !cur(&mut a).roam.as_ref().unwrap().built() {
        crate::grimacsroambuf::step(&mut a);
        steps += 1;
        assert!(steps < 200);
    }
    assert_eq!(raw_text(&mut a), whole);
    // a key builds what is left at once
    find_file(&mut a, "b.org");
    roam_buffer(&mut a);
    assert!(raw_text(&mut a).len() < whole.len());
    key(&mut a, 108, 0);
    assert_eq!(raw_text(&mut a), whole);
}

/// #612: the init file's org-roam-mode-sections: a list as `(list #'a #'b)` or `'(a b)` writes it, an entry
/// with `:unique t`, add-to-list's at the front or at the end; C-h v shows it; a section Grimacs has not is a note.
#[test]
fn the_init_file_lists_the_roam_buffers_sections() {
    use crate::grimacsinit::RoamSection::*;
    let cases: [(&str, Vec<crate::grimacsinit::RoamSection>); 5] = [
        ("", vec![Backlinks { unique: false }, Reflinks]),
        ("(setq org-roam-mode-sections (list #'org-roam-backlinks-section #'org-roam-reflinks-section #'org-roam-unlinked-references-section))\n", vec![Backlinks { unique: false }, Reflinks, Unlinked]),
        ("(setq org-roam-mode-sections '((org-roam-backlinks-section :unique t) org-roam-unlinked-references-section))\n", vec![Backlinks { unique: true }, Unlinked]),
        ("(setq org-roam-mode-sections (list (list #'org-roam-backlinks-section :unique t)))\n(add-to-list 'org-roam-mode-sections #'org-roam-reflinks-section)\n", vec![Reflinks, Backlinks { unique: true }]),
        ("(setq org-roam-mode-sections (list #'org-roam-backlinks-section #'my-section))\n", vec![Backlinks { unique: false }]),
    ];
    for (k, (init, want)) in cases.into_iter().enumerate() {
        let (mut a, _r) = front_init(&format!("rb-init{k}"), init, &[]);
        assert_eq!(st(&mut a).config.vars.roam_sections, want, "{init}");
        assert_eq!(probe(&mut a, "init.errors"), "0", "{init}");
        assert_eq!(probe(&mut a, "init.notes"), if k == 4 { "1" } else { "0" }, "{init}");
    }
    let (mut a, _r) = front_init("rb-init-v", "(setq org-roam-mode-sections '((org-roam-backlinks-section :unique t) org-roam-reflinks-section))\n", &[]);
    let v = crate::grimacsinit::var_value(&st(&mut a).config, "org-roam-mode-sections").unwrap();
    assert_eq!(v.print(), "((org-roam-backlinks-section :unique t) org-roam-reflinks-section)");
}

// ---- org-roam's node commands (grimacsroamedit.rs) ----

/// C-x u.
fn undo(a: &mut App) {
    key(a, 45, C);
    key(a, 22, 0);
}

/// The text of buffer `name`, in front or not.
fn text_of(a: &mut App, name: &str) -> String {
    let i = buf_index(a, name).unwrap_or_else(|| panic!("{name}"));
    st(a).bufs[i].doc.buf.text().to_string()
}

/// #612: M-x org-roam-extract-subtree asks for the path org-roam offers ("Extract node to: ", the time and the
/// heading's slug), writes the subtree as its own note with org-roam's file node (the drawer with the id made for
/// it first, `#+title:` and the tags as `#+filetags:`, the child a top heading), indexes it at once and saves the
/// source without it; one undo takes the cut back. Before the first heading: "Already a top-level node"; a path
/// that is there: "... exists. Aborting".
#[test]
fn extract_subtree_makes_the_heading_a_note_of_its_own() {
    let src = "#+title: Source\n\n* Top heading :t1:\n:PROPERTIES:\n:ROAM_ALIASES: \"Alt name\"\n:END:\nText\n** Child\nchild text\n* Other\n";
    let (mut a, r) = roam_front("rx-extract", None, &[("s.org", src), ("taken.org", "#+title: Taken\n")]);
    find_file(&mut a, "s.org");
    mx(&mut a, "org-roam-extract-subtree");
    assert_eq!((probe(&mut a, "mini"), probe(&mut a, "echo")), (String::new(), "Already a top-level node".to_string()));
    cur(&mut a).doc.buf.set_caret(src.find("Text").unwrap(), false);
    mx(&mut a, "org-roam-extract-subtree");
    assert_eq!(probe(&mut a, "mini"), "Extract node to: ");
    let path = probe(&mut a, "mini.input");
    assert!(path.ends_with("-top_heading.org") && path.len() == 14 + "-top_heading.org".len(), "{path}");
    // (a name that is there: refused, nothing changed)
    key(&mut a, 30, C);
    key(&mut a, 37, C);
    typ(&mut a, "taken.org");
    key(&mut a, RET, 0);
    assert_eq!(probe(&mut a, "echo"), "taken.org exists. Aborting");
    assert_eq!(raw_text(&mut a), src);
    mx(&mut a, "org-roam-extract-subtree");
    let path = probe(&mut a, "mini.input"); // (asked for anew: its time may be a second later)
    key(&mut a, RET, 0);
    let new = std::fs::read_to_string(r.join("notes").join(&path)).unwrap();
    let id = new.lines().find_map(|l| l.strip_prefix(":ID:")).unwrap().trim().to_string();
    assert_eq!(new, format!(":PROPERTIES:\n:ROAM_ALIASES: \"Alt name\"\n:ID:       {id}\n:END:\n#+title: Top heading\n#+filetags: :t1:\nText\n* Child\nchild text\n"));
    let n = crate::roam::roam_node(&id).expect("indexed at once");
    assert_eq!((n.file.as_str(), n.level, n.title.as_str()), (path.as_str(), 0, "Top heading"));
    let left = "#+title: Source\n\n* Other\n";
    assert_eq!((raw_text(&mut a), probe(&mut a, "dirty")), (left.to_string(), "0".to_string()));
    assert_eq!(std::fs::read_to_string(r.join("notes/s.org")).unwrap(), left, "the source saved");
    undo(&mut a);
    assert_eq!(raw_text(&mut a), src, "one undo: the subtree back as it was");
}

const RA: &str = ":PROPERTIES:\n:ID:       A-1\n:END:\n#+title: Alpha\n\nAlpha text.\n* Moving :m:\n:PROPERTIES:\n:ID:       M-1\n:END:\nmoving body\n** Sub\n* Stay\nstay body\n";
const RB: &str = ":PROPERTIES:\n:ID:       B-1\n:END:\n#+title: Beta\n\nBeta text.\n* Target\n:PROPERTIES:\n:ID:       T-1\n:END:\ntarget body\n** Existing child\n* Later\n";

/// M-x org-roam-refile with `title` typed and RET.
fn refile_to(a: &mut App, title: &str) {
    mx(a, "org-roam-refile");
    assert_eq!(probe(a, "mini"), "Node: ");
    typ(a, title);
    key(a, RET, 0);
}

/// #612: M-x org-roam-refile moves the subtree at point last under the node picked, a level below it, its tags
/// aligned (the texts org-roam 20260425 left); the target's buffer is made without being shown, and undo works in
/// both buffers. A file node takes it as a top heading at the note's end.
#[test]
fn refile_moves_the_subtree_under_the_node_picked() {
    let (mut a, _r) = roam_front("rx-refile", None, &[("a.org", RA), ("b.org", RB)]);
    find_file(&mut a, "a.org");
    cur(&mut a).doc.buf.set_caret(RA.find("moving body").unwrap(), false);
    refile_to(&mut a, "Target");
    assert_eq!(probe(&mut a, "buffer"), "a.org");
    let a_left = ":PROPERTIES:\n:ID:       A-1\n:END:\n#+title: Alpha\n\nAlpha text.\n* Stay\nstay body\n";
    assert_eq!(raw_text(&mut a), a_left);
    let moving = format!("** Moving{}:m:", " ".repeat(77 - 9 - 3));
    let b_now = format!(":PROPERTIES:\n:ID:       B-1\n:END:\n#+title: Beta\n\nBeta text.\n* Target\n:PROPERTIES:\n:ID:       T-1\n:END:\ntarget body\n** Existing child\n{moving}\n:PROPERTIES:\n:ID:       M-1\n:END:\nmoving body\n*** Sub\n* Later\n");
    assert_eq!(text_of(&mut a, "b.org"), b_now);
    // the rest of a.org to Beta's file node: last, a top heading
    cur(&mut a).doc.buf.set_caret(a_left.find("stay body").unwrap(), false);
    refile_to(&mut a, "Beta");
    assert_eq!(raw_text(&mut a), ":PROPERTIES:\n:ID:       A-1\n:END:\n#+title: Alpha\n\nAlpha text.\n");
    assert_eq!(text_of(&mut a, "b.org"), format!("{b_now}* Stay\nstay body\n"));
    // undo in a.org, then in b.org
    undo(&mut a);
    undo(&mut a);
    assert_eq!(raw_text(&mut a), RA);
    find_file(&mut a, "b.org");
    undo(&mut a);
    undo(&mut a);
    assert_eq!(raw_text(&mut a), RB);
}

/// #612: before the first heading org-roam-refile moves the whole note (demoted first: its title the heading, its
/// tags the heading's); the note left empty is deleted and its buffer killed, without a question, once the target
/// is on disk with the moved text (written at once, not 2 s later by the auto-save). A target that cannot be
/// written ("Cannot write %s") moves nothing: the source note and its file stay as they were.
#[test]
fn refile_of_a_file_node_deletes_the_note_it_empties() {
    let ra = ":PROPERTIES:\n:ID:       A-1\n:ROAM_ALIASES: al\n:END:\n#+title: Alpha\n#+filetags: :t:\n\nAlpha text.\n* Sub\nsub\n";
    let rb = ":PROPERTIES:\n:ID:       B-1\n:END:\n#+title: Beta\n\nBeta text.\n";
    let (mut a, r) = roam_front("rx-refile-file", None, &[("a.org", ra), ("b.org", rb)]);
    find_file(&mut a, "a.org");
    cur(&mut a).doc.buf.set_caret(ra.find("Alpha text").unwrap(), false);
    refile_to(&mut a, "Beta");
    assert!(!r.join("notes/a.org").exists(), "a.org deleted");
    assert!(!probe(&mut a, "buffer.list").split('|').any(|b| b == "a.org"), "its buffer killed");
    assert!(crate::roam::roam_node("A-1").is_none_or(|n| n.file != "a.org"));
    let alpha = format!("* Alpha{}:t:", " ".repeat(77 - 7 - 3));
    let moved = format!("{rb}{alpha}\n:PROPERTIES:\n:ID:       A-1\n:ROAM_ALIASES: al\n:END:\n\nAlpha text.\n** Sub\nsub\n");
    assert_eq!(std::fs::read_to_string(r.join("notes/b.org")).unwrap(), moved, "b.org written before a.org went");
    assert_eq!(text_of(&mut a, "b.org"), moved);
    // a target in a folder that cannot be written to
    let r = std::env::temp_dir().join(format!("grimoire-grimacs-rx-refile-ro-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    let sub = r.join("notes/sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("b.org"), rb).unwrap();
    let (mut a, r) = front_in(&r, &[("a.org", ra)]);
    assert!(crate::roam::roam_sync_now(30_000));
    find_file(&mut a, "a.org");
    cur(&mut a).doc.buf.set_caret(ra.find("Alpha text").unwrap(), false);
    let mode = |m: u32| std::fs::set_permissions(&sub, std::os::unix::fs::PermissionsExt::from_mode(m)).unwrap();
    mode(0o555);
    refile_to(&mut a, "Beta");
    let (echo, src, dst) = (probe(&mut a, "echo"), std::fs::read_to_string(r.join("notes/a.org")), std::fs::read_to_string(sub.join("b.org")));
    mode(0o755);
    assert_eq!(echo, "Cannot write sub/b.org");
    assert_eq!(src.ok().as_deref(), Some(ra), "a.org kept");
    assert_eq!(dst.ok().as_deref(), Some(rb));
    assert_eq!((probe(&mut a, "buffer"), raw_text(&mut a)), ("a.org".to_string(), ra.to_string()), "nothing cut");
    assert_eq!(text_of(&mut a, "b.org"), rb, "nothing left in the target's buffer");
    let ti = buf_index(&mut a, "b.org").unwrap();
    assert!(!st(&mut a).bufs[ti].doc.readonly && !st(&mut a).bufs[ti].dirty, "its save failed, the insertion undone");
}

/// #612: with a region org-roam-refile moves the region when it is a tree (org-roam deletes from point instead,
/// which is the region only when point is at its start: Grimacs deletes the region either way); a region that is
/// no tree is refused with Org's words; the node at point is no target.
#[test]
fn refile_of_a_region_and_its_refusals() {
    let ra = ":PROPERTIES:\n:ID:       A-1\n:END:\n#+title: Alpha\n\nIntro.\n* R1\nr1 body\n* R2\nr2 body\n* Keep\nkeep body\n";
    let rb = ":PROPERTIES:\n:ID:       B-1\n:END:\n#+title: Beta\n\nBeta text.\n* H\n:PROPERTIES:\n:ID:       H-1\n:END:\nh text\n";
    let (mut a, _r) = roam_front("rx-refile-region", None, &[("a.org", ra), ("b.org", rb)]);
    find_file(&mut a, "a.org");
    // (no tree: nothing moves)
    cur(&mut a).doc.buf.set_caret(ra.find("Intro").unwrap(), false);
    cur(&mut a).doc.buf.set_caret(ra.find("* R1").unwrap(), true);
    refile_to(&mut a, "H");
    assert_eq!(probe(&mut a, "echo"), "The kill is not a (set of) tree(s).  Use ‘C-y’ to yank anyway");
    assert_eq!(raw_text(&mut a), ra);
    // (the node at point: refused)
    cur(&mut a).doc.buf.set_caret(ra.find("Intro").unwrap(), false);
    refile_to(&mut a, "Alpha");
    assert_eq!(probe(&mut a, "echo"), "Target is the same as current node");
    // R1 and R2, point at the region's end
    cur(&mut a).doc.buf.set_caret(ra.find("* R1").unwrap(), false);
    cur(&mut a).doc.buf.set_caret(ra.find("* Keep").unwrap(), true);
    refile_to(&mut a, "H");
    assert_eq!(raw_text(&mut a), ":PROPERTIES:\n:ID:       A-1\n:END:\n#+title: Alpha\n\nIntro.\n* Keep\nkeep body\n");
    assert_eq!(text_of(&mut a, "b.org"), format!("{rb}** R1\nr1 body\n** R2\nr2 body\n"));
}

/// #612: M-x org-roam-ref-find lists every node's refs as org-roam's refs table keeps them (a web address without
/// its scheme, a citation's key without its @), and visits the node of the one picked.
#[test]
fn ref_find_visits_the_node_of_a_ref() {
    let cite = ":PROPERTIES:\n:ID:       K\n:ROAM_REFS: @smith2026\n:END:\n#+title: Smith\n\n* Notes\n";
    let (mut a, _r) = roam_front("rx-ref-find", None, &[("b.org", BEE), ("k.org", cite)]);
    mx(&mut a, "org-roam-ref-find");
    assert_eq!(probe(&mut a, "mini"), "Ref: ");
    assert_eq!((probe(&mut a, "mini.row.1"), probe(&mut a, "mini.row.2")), ("//example.org/bee".to_string(), "smith2026".to_string()));
    typ(&mut a, "smith");
    key(&mut a, RET, 0);
    assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "caret")), ("k.org".to_string(), "0".to_string()));
}

/// #612: M-x org-roam-promote-entire-buffer and org-roam-demote-entire-buffer, each one undo step; promote refuses
/// a note of two top headings with org-roam's words.
#[test]
fn promote_and_demote_the_entire_buffer() {
    let p = "* Only heading :x:\n:PROPERTIES:\n:ID:       P-1\n:END:\nBody.\n** Sub\n";
    let (mut a, _r) = roam_front("rx-promote", None, &[("p.org", p), ("two.org", "* A\n* B\n")]);
    find_file(&mut a, "p.org");
    mx(&mut a, "org-roam-promote-entire-buffer");
    let promoted = ":PROPERTIES:\n:ID:       P-1\n:END:\n#+title: Only heading\n#+filetags: :x:\nBody.\n* Sub\n";
    assert_eq!(raw_text(&mut a), promoted);
    mx(&mut a, "org-roam-demote-entire-buffer");
    let head = format!("* Only heading{}:x:", " ".repeat(77 - 14 - 3));
    assert_eq!(raw_text(&mut a), format!("{head}\n:PROPERTIES:\n:ID:       P-1\n:END:\nBody.\n** Sub\n"));
    undo(&mut a);
    assert_eq!(raw_text(&mut a), promoted);
    undo(&mut a);
    assert_eq!(raw_text(&mut a), p);
    find_file(&mut a, "two.org");
    mx(&mut a, "org-roam-promote-entire-buffer");
    assert_eq!(probe(&mut a, "echo"), "Cannot promote: multiple root headings or there is extra file-level text");
    assert_eq!(raw_text(&mut a), "* A\n* B\n");
}
