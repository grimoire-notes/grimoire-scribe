// Grimacs's notes and nodes (#492, lane L2): roamfile's reading and edits, roamid's ids and names, roamindex's cache
// and steps, and roam.rs's queries over tests/fixtures/roam/notes (synthetic notes; docs/GRIMACS.md section 4).
mod testlib;

use grimoire::prelude::*;
use grimoire::roam::*;
use grimoire::roam::Template;
use grimoire::roamfile::{self, FileLink};
use grimoire::roamid;
use grimoire::roamindex::*;
use grimoire::textview::{dialect_of, textdoc_bytes, textdoc_edits, textdoc_open, Dialect, ReadOnlyWhy, TextEdit};
use std::path::{Path, PathBuf};
use testlib::tl_tmp;

const P: &str = "0A1B2C3D-1111-4AAA-8AAA-";

/// A fixture id: `P` and the tail padded to 12 digits.
fn id(tail: &str) -> String {
    format!("{P}{tail:0>12}")
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/roam/notes")
}

/// A store root of the test's own with an empty notes folder.
fn root(tag: &str) -> PathBuf {
    let r = PathBuf::from(tl_tmp()).join(format!("roam-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(r.join("notes")).unwrap();
    assert_eq!(store_init(r.to_str().unwrap()), 0);
    r
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = e.file_type().unwrap();
        let dst = to.join(e.file_name());
        if t.is_dir() {
            copy_tree(&e.path(), &dst);
        } else if t.is_file() {
            std::fs::copy(e.path(), &dst).unwrap();
        }
    }
}

/// Every file below `dir` with its bytes, sorted by path.
fn tree_bytes(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            if e.file_type().unwrap().is_dir() {
                walk(base, &p, out);
            } else {
                out.push((p.strip_prefix(base).unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()));
            }
        }
    }
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// A root holding a copy of the fixture notes.
fn fixture_root(tag: &str) -> PathBuf {
    let r = root(tag);
    copy_tree(&fixtures(), &r.join("notes"));
    r
}

/// The fixture's notes that are notes (not hidden, not auto-save files), relative to the folder.
fn fixture_notes() -> Vec<String> {
    tree_bytes(&fixtures()).into_iter().map(|(p, _)| p).filter(|p| roam_rel_ok(p, true)).collect()
}

/// Edits applied to a text, end to start (each must end at or before the start of the one before it).
fn apply(text: &str, edits: &[TextEdit]) -> String {
    let mut s = text.to_string();
    let mut last = usize::MAX;
    for e in edits {
        assert!(e.at + e.del <= last, "edits run end to start: {edits:?}");
        s.replace_range(e.at..e.at + e.del, &e.ins);
        last = e.at;
    }
    s
}

fn set_age(p: &Path, age_s: u64) {
    let when = std::time::SystemTime::now() - std::time::Duration::from_secs(age_s);
    std::fs::File::options().write(true).open(p).unwrap().set_modified(when).unwrap();
}

/// On this thread and until it is dropped, every note as written a while ago: one written this moment is read again by
/// the next pass whatever its file says (filestamp.rs).
struct Settled;
fn settled() -> Settled {
    grimoire::filestamp::filestamp_later_for_tests(5);
    Settled
}
impl Drop for Settled {
    fn drop(&mut self) {
        grimoire::filestamp::filestamp_later_for_tests(0);
    }
}

fn node<'a>(p: &'a roamfile::Parsed, id: &str) -> &'a RoamNode {
    p.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| panic!("no node {id} in {:?}", p.nodes))
}

fn targets(p: &roamfile::Parsed) -> Vec<(char, Option<&str>, &str)> {
    p.links.iter().map(|l: &FileLink| (l.kind as char, l.src.as_deref(), l.target.as_str())).collect()
}

// ---- reading `.org` ----

// The file's drawer: only `#` comment lines may come before it, no blank line, as org-roam reads it (the fixtures
// 20261201150000-blank_first.org and 20261201151500-comment_first.org, checked by tools/roam_emacs_check.sh).
#[test]
fn a_file_drawer_after_a_blank_line_is_no_node() {
    let d = ":PROPERTIES:\n:ID:       F-1\n:END:\n#+title: T\n";
    for (pre, nodes) in [("", 1), ("# c\n", 1), ("# c\n#\n", 1), ("\n", 0), ("# c\n\n", 0), ("  \n", 0), ("#+title: T\n", 0)] {
        let p = roamfile::parse("a.org", &format!("{pre}{d}"), Dialect::Org, 0);
        assert_eq!(p.nodes.len(), nodes, "{pre:?}");
    }
}

// Plain `id:X` and angle `<id:X>` links are id links, as org-roam indexes them (not in verbatim); an org-cite ref in
// `:ROAM_REFS:` is its keys, as org-roam keeps them.
#[test]
fn plain_and_angle_id_links_and_cite_refs() {
    let t = ":PROPERTIES:\n:ID:       F-1\n:ROAM_REFS: https://x.org/a @k1 [cite:@k2] [cite/t:@k3;@k4]\n:END:\n#+title: T\n\n\
see id:A-1 here, <id:B-1> and [[id:C-1][c]]; not =id:D-1=.\n";
    let p = roamfile::parse("a.org", t, Dialect::Org, 0);
    assert_eq!(node(&p, "F-1").refs, ["https://x.org/a", "@k1", "@k2", "@k3", "@k4"]);
    assert_eq!(targets(&p), [('n', Some("F-1"), "A-1"), ('n', Some("F-1"), "B-1"), ('n', Some("F-1"), "C-1")]);
}

// Blocks: a begin counts only when its own end comes before the next heading; src, example, export and comment are
// verbatim (no links read). A note of nothing but begins with no end (as long as a note may be) reads in one pass.
#[test]
fn blocks_end_before_the_next_heading_and_read_in_one_pass() {
    let t = ":PROPERTIES:\n:ID:       F-1\n:END:\n#+begin_src x\n[[id:A]]\n#+END_SRC\n#+begin_quote\n[[id:B]]\n#+end_quote\n\
#+begin_example\n[[id:C]]\n* H\n#+end_example\n#+begin_src\n#+begin_example\n[[id:D]]\n#+end_example\n[[id:E]]\n#+end_srcx\n";
    let p = roamfile::parse("a.org", t, Dialect::Org, 0);
    let got: Vec<&str> = targets(&p).into_iter().map(|(_, _, t)| t).collect();
    assert_eq!(got, ["B", "C", "E"]);
    let big = "#+begin_src\n".repeat(256 * 1024 / 12);
    let t0 = std::time::Instant::now();
    let p = roamfile::parse("big.org", &big, Dialect::Org, 0);
    assert!(p.nodes.is_empty());
    assert!(t0.elapsed() < std::time::Duration::from_millis(400), "{:?}", t0.elapsed());
}

#[test]
fn org_file_and_heading_nodes_are_read_as_org_roam_reads_them() {
    let t = "# a comment\n:properties:\n:id:       F-1\n:ROAM_ALIASES: \"Alias with spaces\" alias2\n:ROAM_ALIASES+: third\n\
:ROAM_REFS: https://example.org @key\n:END:\n#+TITLE: Waves\n#+filetags: :physics:waves:\n#+title: and [[id:X][more]]\n\n\
* TODO [#A] Interference [1/2] :a:\n:PROPERTIES:\n:ID:       H-1\n:END:\n** Beats :b:a:\nSCHEDULED: <2026-12-02 Wed>\n:PROPERTIES:\n\
:ID: H-2\n:END:\n*** COMMENT kept :c:\n  :PROPERTIES:\n  :ID: H-3\n  :END:\n* Excluded\n:PROPERTIES:\n:ID: H-4\n:ROAM_EXCLUDE: t\n:END:\n\
* Not excluded\n:PROPERTIES:\n:ID: H-5\n:ROAM_EXCLUDE: nil\n:END:\n* Gap\n\n:PROPERTIES:\n:ID: H-6\n:END:\n* Bad drawer\n:PROPERTIES:\n\
:ID: H-7\n\n:END:\n*\tTab is no heading\n* \n:PROPERTIES:\n:ID: H-8\n:END:\n";
    let p = roamfile::parse("dir/waves.org", t, Dialect::Org, 7);
    let ids: Vec<&str> = p.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["F-1", "H-1", "H-2", "H-3", "H-5"]);
    let f = node(&p, "F-1");
    assert_eq!((f.title.as_str(), f.level, f.pos, f.file.as_str(), f.mtime), ("Waves and more", 0, 0, "dir/waves.org", 7));
    assert_eq!(f.aliases, ["Alias with spaces", "alias2", "third"]);
    assert_eq!(f.refs, ["https://example.org", "@key"]);
    assert_eq!(f.tags, ["physics", "waves"]);
    let h1 = node(&p, "H-1");
    assert_eq!((h1.title.as_str(), h1.level, h1.olp.len()), ("Interference [1/2]", 1, 0));
    assert_eq!(h1.pos, t.find("* TODO").unwrap());
    assert_eq!(h1.tags, ["physics", "waves", "a"]);
    let h2 = node(&p, "H-2");
    assert_eq!((h2.title.as_str(), h2.level), ("Beats", 2));
    assert_eq!(h2.olp, ["Interference"], "statistics cookies leave the outline path");
    // (a tag met twice is kept where it comes last: the heading's own order)
    assert_eq!(h2.tags, ["physics", "waves", "b", "a"]);
    let h3 = node(&p, "H-3");
    assert_eq!((h3.title.as_str(), h3.olp.clone()), ("COMMENT kept", vec!["Interference".to_string(), "Beats".to_string()]));
    assert_eq!(p.title, "Waves and more");
    assert_eq!(p.todos.len(), 1);
    let td = &p.todos[0];
    assert_eq!((td.keyword.as_str(), td.title.as_str(), td.line, td.level, td.done), ("TODO", "Interference [1/2]", 12, 1, false));
    assert_eq!((td.file.as_str(), td.file_title.as_str(), td.tags.clone()), ("dir/waves.org", "Waves and more", vec!["physics".to_string(), "waves".into(), "a".into()]));
}

#[test]
fn org_file_nodes_need_their_drawer_first() {
    let none = |t: &str| roamfile::parse("x.org", t, Dialect::Org, 0).nodes.is_empty();
    assert!(none("#+title: T\n:PROPERTIES:\n:ID: A\n:END:\n"), "a keyword before the drawer");
    assert!(none("Text\n:PROPERTIES:\n:ID: A\n:END:\n"));
    assert!(none(":PROPERTIES:\n:ID: A\n"), "no :END:");
    assert!(none(":PROPERTIES:\n:ID:\n:END:\n"), "an empty id");
    assert!(none("* H\n:PROPERTIES:\n:ID: A\n:END:\n") == false);
    assert!(none("\n\n# c\n#\n:PROPERTIES:\n:ID: A\n:END:\n"), "a blank line before the drawer (org-roam's rule)");
    let p = roamfile::parse("sub/no title.org", "# c\n#\n:PROPERTIES:\n:ID: A\n:END:\nBody\n", Dialect::Org, 0);
    assert_eq!((p.nodes[0].id.as_str(), p.nodes[0].title.as_str()), ("A", "sub/no title"), "no #+title: the path without its extension");
    // (a byte order mark is not part of the first line)
    let p = roamfile::parse("b.org", "\u{feff}:PROPERTIES:\n:ID: B\n:END:\n#+title: Bom\n", Dialect::Org, 0);
    assert_eq!(p.nodes[0].title, "Bom");
    // (CRLF: the same nodes, positions in the file's own bytes)
    let lf = ":PROPERTIES:\n:ID: C\n:END:\n#+title: Crlf\n\n* H :t:\n:PROPERTIES:\n:ID: D\n:END:\n[[id:C][back]]\n";
    let crlf = lf.replace('\n', "\r\n");
    let (a, b) = (roamfile::parse("c.org", lf, Dialect::Org, 0), roamfile::parse("c.org", &crlf, Dialect::Org, 0));
    assert_eq!(a.nodes.iter().map(|n| (&n.id, &n.title, &n.tags)).collect::<Vec<_>>(), b.nodes.iter().map(|n| (&n.id, &n.title, &n.tags)).collect::<Vec<_>>());
    assert_eq!(b.nodes[1].pos, crlf.find("* H").unwrap());
    assert_eq!(b.links[0].pos, crlf.find("[[id:C]").unwrap());
}

#[test]
fn org_links_are_read_where_org_roam_reads_them() {
    let t = ":PROPERTIES:\n:ID: F\n:END:\n#+caption: [[id:K][in a keyword]]\nBefore [[id:A][a]] https://example.org/x\n\
#+begin_src elisp\n[[id:NO1]]\n#+end_src\n#+BEGIN_EXAMPLE\n[[id:NO2]]\n#+END_EXAMPLE\n#+begin_comment\n[[id:NO3]]\n#+end_comment\n\
#+begin_export html\n[[id:NO4]]\n#+end_export\n# [[id:NO5]]\n: [[id:NO6]]\n=[[id:NO7]]= ~[[id:NO8]]~\n#+transclude: [[id:NO9]]\n\
#+begin_quote\n[[id:Q]]\n#+end_quote\n| [[id:T]] |\n* Heading [[id:HL][in a heading]]\n:PROPERTIES:\n:ID: H\n:ROAM_REFS: [[id:NO10]]\n:OTHER: [[id:PROP]]\n:END:\n\
[[file:a.org::*X][f]] [[grimoire:n:Book:p3][page]] [[Some title]] [[roam:Other title]]\n** Child\n[[id:C][child's link goes to H]]\n\
* Excluded\n:PROPERTIES:\n:ID: E\n:ROAM_EXCLUDE: t\n:END:\n[[id:EX]]\n#+begin_src\n* a heading breaks an unclosed block\n[[id:AFTER]]\n";
    let p = roamfile::parse("l.org", t, Dialect::Org, 0);
    let got = targets(&p);
    assert_eq!(
        got,
        [
            ('n', Some("F"), "K"),
            ('n', Some("F"), "A"),
            ('w', Some("F"), "https://example.org/x"),
            ('n', Some("F"), "Q"),
            ('n', Some("F"), "T"),
            ('n', Some("H"), "HL"),
            ('n', Some("H"), "PROP"),
            ('f', Some("H"), "a.org::*X"),
            ('p', Some("H"), "n:Book:p3"),
            ('t', Some("H"), "Some title"),
            ('t', Some("H"), "Other title"),
            ('n', Some("H"), "C"),
            ('n', Some("F"), "EX"),
            ('n', Some("F"), "AFTER"),
        ]
    );
    // (a keyword before the drawer: no file node, and the links outside any heading's node count for nothing)
    let p = roamfile::parse("k.org", &format!("#+caption: x\n{t}"), Dialect::Org, 0);
    assert_eq!(targets(&p).iter().filter(|l| l.1 == Some("F")).count(), 0);
    assert_eq!(targets(&p).iter().filter(|l| l.1 == Some("H")).count(), 7);
    let p = roamfile::parse("n.org", "#+title: No id\n[[id:A]]\n* H\n[[id:B]]\n", Dialect::Org, 0);
    assert!(p.links.is_empty() && p.nodes.is_empty());
    assert_eq!(p.title, "No id");
}

#[test]
fn org_todo_keywords_come_from_the_file() {
    let t = "#+TODO: TODO NEXT | DONE CANCELLED\n#+TYP_TODO: BUG(b) | FIXED\n* TODO a\n* NEXT b\n* DONE c\n* CANCELLED d\n* BUG e\n* FIXED f\n* todo g\n* WAIT h\n";
    let p = roamfile::parse("t.org", t, Dialect::Org, 0);
    let got: Vec<(&str, bool, &str)> = p.todos.iter().map(|t| (t.keyword.as_str(), t.done, t.title.as_str())).collect();
    assert_eq!(got, [("TODO", false, "a"), ("NEXT", false, "b"), ("DONE", true, "c"), ("CANCELLED", true, "d"), ("BUG", false, "e"), ("FIXED", true, "f")]);
    // (a file's own keywords replace TODO and DONE, as Org's do)
    let p = roamfile::parse("t.org", "#+TODO: NEXT | OK\n* TODO x\n* NEXT y\n", Dialect::Org, 0);
    assert_eq!(p.todos.iter().map(|t| t.keyword.as_str()).collect::<Vec<_>>(), ["NEXT"]);
    let p = roamfile::parse("t.org", "* TODO x\n* DONE y\n* Done z\n", Dialect::Org, 0);
    assert_eq!(p.todos.iter().map(|t| (t.keyword.as_str(), t.done, t.line)).collect::<Vec<_>>(), [("TODO", false, 1), ("DONE", true, 2)]);
}

// ---- reading `.md` ----

#[test]
fn md_nodes_are_read_as_md_roam_reads_them() {
    let t = "---\nid: 20261201120000\ntitle: Markdown one\nroam_aliases: [\"Md alias\", 'Single', Plain]\nroam_refs: https://example.com @cite\n\
tags: #a #b-c @d\nother: path/#no s#no\ntags2: [x, y]\n---\n\nLinks [Waves](id:W1) and [[Markdown two]] and [[id:W2][w]] and [f](other.md)\n\
```\n[no](id:NO)\n```\n~~~~\n[[No]]\n~~~~\n";
    let p = roamfile::parse("m.md", t, Dialect::Md, 3);
    assert_eq!(p.nodes.len(), 1);
    let n = &p.nodes[0];
    assert_eq!((n.id.as_str(), n.title.as_str(), n.level, n.pos, n.dialect, n.mtime), ("20261201120000", "Markdown one", 0, 0, Dialect::Md, 3));
    assert_eq!(n.aliases, ["Md alias", "Single", "Plain"]);
    assert_eq!(n.refs, ["https://example.com", "@cite"]);
    assert_eq!(n.tags, ["a", "b-c", "d"], "#tags and @tags of the front matter, not after / or s, not the refs' @cite");
    assert_eq!(targets(&p), [('n', Some("20261201120000"), "W1"), ('t', Some("20261201120000"), "Markdown two"), ('n', Some("20261201120000"), "W2"), ('f', Some("20261201120000"), "other.md")]);
    // (tags: [a, b] lists too; no front matter or no id: no node and no links)
    let p = roamfile::parse("l.md", "---\nid: L\ntags: [x, \"y z\"]\n---\n", Dialect::Md, 0);
    assert_eq!(p.nodes[0].tags, ["x", "y z"]);
    assert_eq!(p.nodes[0].title, "l", "no title: the path without its extension");
    assert!(roamfile::parse("n.md", "id: X\n[a](id:B)\n", Dialect::Md, 0).nodes.is_empty());
    assert!(roamfile::parse("n.md", "---\ntitle: T\n---\n[a](id:B)\n", Dialect::Md, 0).links.is_empty());
}

// ---- edits: golden bytes (Emacs 31.1, Org 9.8.7, org-roam 20260425.1623 in batch on this Mac) ----

/// The edits applied, the id they made shown as `ID`.
fn edited(text: &str, edits: &[TextEdit], made: &str) -> String {
    let out = apply(text, edits);
    if made.is_empty() {
        out
    } else {
        out.replace(made, "ID")
    }
}

fn ensure(text: &str, d: Dialect, at: usize) -> String {
    let (e, id) = roamfile::ensure_id(text, d, at);
    edited(text, &e, &id)
}

#[test]
fn ids_are_made_as_org_id_get_create_makes_them() {
    let o = Dialect::Org;
    assert_eq!(ensure("#+title: T\n\nBody\n", o, 0), ":PROPERTIES:\n:ID:       ID\n:END:\n#+title: T\n\nBody\n");
    assert_eq!(ensure("# c\n#\n#+title: T\n", o, 0), "# c\n#\n:PROPERTIES:\n:ID:       ID\n:END:\n#+title: T\n");
    assert_eq!(ensure("\n\n#+title: T\n", o, 0), ":PROPERTIES:\n:ID:       ID\n:END:\n\n\n#+title: T\n");
    assert_eq!(ensure("", o, 0), ":PROPERTIES:\n:ID:       ID\n:END:\n");
    let t = "#+title: T\n* H\nbody\n";
    assert_eq!(ensure(t, o, t.find("* H").unwrap() + 2), "#+title: T\n* H\n:PROPERTIES:\n:ID:       ID\n:END:\nbody\n");
    let t = "* H\nSCHEDULED: <2026-12-02 Wed>\nx\n";
    assert_eq!(ensure(t, o, 0), "* H\nSCHEDULED: <2026-12-02 Wed>\n:PROPERTIES:\n:ID:       ID\n:END:\nx\n");
    assert_eq!(ensure("* H", o, 1), "* H\n:PROPERTIES:\n:ID:       ID\n:END:\n");
    assert_eq!(ensure("* H\n:PROPERTIES:\n:FOO: bar\n:END:\n", o, 0), "* H\n:PROPERTIES:\n:FOO: bar\n:ID:       ID\n:END:\n");
    assert_eq!(ensure("* H\n  :PROPERTIES:\n  :FOO: bar\n  :END:\n", o, 0), "* H\n  :PROPERTIES:\n  :FOO: bar\n  :ID:       ID\n  :END:\n");
    assert_eq!(ensure("* H\r\nx\r\n", o, 0), "* H\r\n:PROPERTIES:\r\n:ID:       ID\r\n:END:\r\nx\r\n");
    let (e, got) = roamfile::ensure_id("* H\n:PROPERTIES:\n:ID:       KEEP\n:END:\n", o, 0);
    assert_eq!((e.len(), got.as_str()), (0, "KEEP"));
    let m = Dialect::Md;
    assert_eq!(ensure("Body\n", m, 0), "---\nid: ID\n---\nBody\n");
    assert_eq!(ensure("---\ntitle: T\n---\n", m, 0), "---\nid: ID\ntitle: T\n---\n");
    let (e, got) = roamfile::ensure_id("---\nid: 2026\n---\n", m, 0);
    assert_eq!((e.len(), got.as_str()), (0, "2026"));
    let (_, made) = roamfile::ensure_id("x", o, 0);
    let b = made.as_bytes();
    assert!(made.len() == 36 && b[14] == b'4' && b"89AB".contains(&b[19]), "{made}");
}

fn add(t: &str, d: Dialect, at: usize, k: RoamKey, v: &str) -> String {
    let e = roamfile::add_value(t, d, at, k, v);
    // (a drawer made here holds a new id: shown as ID)
    let out = apply(t, &e);
    match out.find(":ID:       ").filter(|_| !t.contains(":ID:")) {
        Some(i) => out.replace(&out[i + 11..i + 47], "ID"),
        None => out,
    }
}

fn remove(t: &str, d: Dialect, at: usize, k: RoamKey, v: &str) -> String {
    apply(t, &roamfile::remove_value(t, d, at, k, v))
}

#[test]
fn aliases_and_refs_are_written_as_org_roam_writes_them() {
    let o = Dialect::Org;
    let h = "* H\n:PROPERTIES:\n:ID:       X\n:ROAM_ALIASES: b\n:END:\n";
    assert_eq!(add(h, o, 0, RoamKey::Alias, "a c"), "* H\n:PROPERTIES:\n:ID:       X\n:ROAM_ALIASES: \"a c\" b\n:END:\n");
    assert_eq!(add(h, o, 0, RoamKey::Alias, "a\"q"), "* H\n:PROPERTIES:\n:ID:       X\n:ROAM_ALIASES: \"a\\\"q\" b\n:END:\n");
    let two = "* H\n:PROPERTIES:\n:ID:       X\n:ROAM_ALIASES: \"a c\" b\n:END:\n";
    assert_eq!(add(two, o, 0, RoamKey::Alias, "b"), "* H\n:PROPERTIES:\n:ID:       X\n:ROAM_ALIASES: b \"a c\"\n:END:\n");
    assert!(roamfile::add_value(two, o, 0, RoamKey::Alias, "a c").is_empty(), "already first: nothing to do");
    assert_eq!(remove(two, o, 0, RoamKey::Alias, "a c"), "* H\n:PROPERTIES:\n:ID:       X\n:ROAM_ALIASES: b\n:END:\n");
    assert_eq!(remove(h, o, 0, RoamKey::Alias, "b"), "* H\n:PROPERTIES:\n:ID:       X\n:END:\n");
    assert!(roamfile::remove_value(h, o, 0, RoamKey::Alias, "zz").is_empty());
    assert_eq!(add("* H\n:PROPERTIES:\n:ID:       X\n:END:\n", o, 0, RoamKey::Ref, "https://x.org"), "* H\n:PROPERTIES:\n:ID:       X\n:ROAM_REFS: https://x.org\n:END:\n");
    assert_eq!(roamfile::values("* H\n:PROPERTIES:\n:ID: X\n:ROAM_REFS: https://x.org @k\n:END:\n", o, 0, RoamKey::Ref), ["https://x.org", "@k"]);
    // (no drawer: one made, with an id, as org-id-get-create makes it; a value with a line break is refused)
    assert_eq!(add("#+title: T\n", o, 0, RoamKey::Alias, "W"), ":PROPERTIES:\n:ID:       ID\n:ROAM_ALIASES: W\n:END:\n#+title: T\n");
    assert_eq!(add("* H\nx\n", o, 0, RoamKey::Ref, "@k"), "* H\n:PROPERTIES:\n:ID:       ID\n:ROAM_REFS: @k\n:END:\nx\n");
    assert!(roamfile::add_value(h, o, 0, RoamKey::Alias, "a\nb").is_empty() && roamfile::add_value(h, o, 0, RoamKey::Alias, " ").is_empty());
    // (a heading that is no node: its node's values, the nearest enclosing one)
    let nested = ":PROPERTIES:\n:ID:       F\n:END:\n* Not a node\ntext\n";
    assert_eq!(add(nested, o, nested.len() - 2, RoamKey::Alias, "Z"), ":PROPERTIES:\n:ID:       F\n:ROAM_ALIASES: Z\n:END:\n* Not a node\ntext\n");
    // CRLF kept
    let c = "* H\r\n:PROPERTIES:\r\n:ID:       X\r\n:END:\r\n";
    assert_eq!(add(c, o, 0, RoamKey::Alias, "New"), "* H\r\n:PROPERTIES:\r\n:ID:       X\r\n:ROAM_ALIASES: New\r\n:END:\r\n");
    // Markdown: read, never written (DESIGN 8's fifth cut)
    let m = Dialect::Md;
    let a1 = "---\nid: X\ntitle: T\nroam_aliases: [\"Old one\"]\nroam_refs: @key\n---\n\nBody\n";
    assert_eq!(roamfile::values(a1, m, 0, RoamKey::Alias), ["Old one"]);
    assert_eq!(roamfile::values(a1, m, 0, RoamKey::Ref), ["@key"]);
    assert!(roamfile::add_value(a1, m, 0, RoamKey::Alias, "New").is_empty() && roamfile::remove_value(a1, m, 0, RoamKey::Alias, "Old one").is_empty());
    assert!(roamfile::add_value(a1, m, 0, RoamKey::Ref, "https://x").is_empty());
}

#[test]
fn tags_are_written_as_org_roam_writes_them() {
    let o = Dialect::Org;
    let f = ":PROPERTIES:\n:ID:       X\n:END:\n#+title: T\n#+filetags: :a:b:\n";
    assert_eq!(add(f, o, 0, RoamKey::Tag, "c"), ":PROPERTIES:\n:ID:       X\n:END:\n#+title: T\n#+filetags: :c:a:b:\n");
    assert_eq!(remove(f, o, 0, RoamKey::Tag, "a"), ":PROPERTIES:\n:ID:       X\n:END:\n#+title: T\n#+filetags: :b:\n");
    assert_eq!(remove(":PROPERTIES:\n:ID: X\n:END:\n#+FILETAGS: :a:\nx\n", o, 0, RoamKey::Tag, "a"), ":PROPERTIES:\n:ID: X\n:END:\nx\n");
    // (no #+filetags: after the drawer as org-roam-set-keyword puts it)
    let cap = ":PROPERTIES:\n:ID:       X\n:END:\n#+title: T\n#+date: 2026-12-12\n\n";
    assert_eq!(add(cap, o, 0, RoamKey::Tag, "t"), ":PROPERTIES:\n:ID:       X\n:END:\n#+title: T\n#+filetags: :t:\n#+date: 2026-12-12\n\n");
    assert_eq!(add(":PROPERTIES:\n:ID:       X\n:END:\n", o, 0, RoamKey::Tag, "a"), ":PROPERTIES:\n:ID:       X\n:END:\n\n#+filetags: :a:\n");
    assert!(roamfile::add_value(f, o, 0, RoamKey::Tag, "no space").is_empty() && roamfile::add_value(f, o, 0, RoamKey::Tag, "a:b").is_empty());
    // headings: aligned to end at column 77, one space when longer; org-get-tags' inherited tags written too
    let h = "* Heading one :a:\n:PROPERTIES:\n:ID:       X\n:END:\n";
    let got = add(h, o, 0, RoamKey::Tag, "bb");
    let line = got.lines().next().unwrap();
    assert_eq!(line, format!("* Heading one{}:bb:a:", " ".repeat(77 - 6 - 13)));
    assert_eq!(line.chars().count(), 77);
    let long = "* A very long heading that goes on and on and on and on and on and on and on\n:PROPERTIES:\n:ID: X\n:END:\n";
    assert!(add(long, o, 0, RoamKey::Tag, "x").starts_with("* A very long heading that goes on and on and on and on and on and on and on :x:\n"));
    let cjk = "* 日本語の見出し\n:PROPERTIES:\n:ID: X\n:END:\n";
    let line = add(cjk, o, 0, RoamKey::Tag, "t").lines().next().unwrap().to_string();
    assert_eq!((line.chars().count(), line.chars().position(|c| c == ':')), (70, Some(67)), "wide characters count two columns");
    assert_eq!(remove(h, o, 0, RoamKey::Tag, "a"), "* Heading one\n:PROPERTIES:\n:ID:       X\n:END:\n");
    let inh = "#+filetags: :f:\n* H :own:\n:PROPERTIES:\n:ID: X\n:END:\n";
    assert!(add(inh, o, 20, RoamKey::Tag, "n").starts_with(&format!("#+filetags: :f:\n* H{}:n:f:own:\n", " ".repeat(77 - 9 - 3))), "org-roam-tag-add writes the inherited tags onto the heading");
    assert_eq!(roamfile::values(inh, o, 20, RoamKey::Tag), ["f", "own"]);
    let m = Dialect::Md;
    assert!(roamfile::add_value("---\nid: X\ntags: #a\n---\n", m, 0, RoamKey::Tag, "b").is_empty());
    assert!(roamfile::remove_value("---\nid: X\ntags: #a #b\n---\n", m, 0, RoamKey::Tag, "a").is_empty());
    assert_eq!(roamfile::values("---\nid: X\ntags: [a, b]\n---\n", m, 0, RoamKey::Tag), ["a", "b"]);
    assert_eq!(roamfile::values("---\nid: X\ntags: #a\nx: #b\n---\n", m, 0, RoamKey::Tag), ["a", "b"]);
}

#[test]
fn todo_keywords_cycle_as_org_todo_cycles_them() {
    let o = Dialect::Org;
    let cyc = |t: &str| apply(t, &roamfile::todo_cycle(t, o, 2));
    assert_eq!(cyc("* TODO Task :t:\n"), "* DONE Task :t:\n");
    assert_eq!(cyc("* DONE Task\n"), "* Task\n");
    assert_eq!(cyc("* Task\n"), "* TODO Task\n");
    assert_eq!(cyc("* \n"), "* TODO\n");
    assert_eq!(cyc("* DONE\n"), "* \n");
    let seq = "#+TODO: TODO NEXT | DONE\n";
    let at = |t: &str| apply(t, &roamfile::todo_cycle(t, o, seq.len() + 2));
    assert_eq!(at(&format!("{seq}* TODO a\n")), format!("{seq}* NEXT a\n"));
    assert_eq!(at(&format!("{seq}* NEXT a\n")), format!("{seq}* DONE a\n"));
    assert_eq!(at(&format!("{seq}* DONE a\n")), format!("{seq}* a\n"));
    let typ = "#+TYP_TODO: ME YOU | DONE\n";
    assert_eq!(apply(&format!("{typ}* YOU a\n"), &roamfile::todo_cycle(&format!("{typ}* YOU a\n"), o, typ.len())), format!("{typ}* DONE a\n"));
    assert_eq!(cyc("* TODO Task\r\n"), "* DONE Task\r\n");
    assert!(roamfile::todo_cycle("Text\n* H\n", o, 1).is_empty(), "above the first heading");
    assert!(roamfile::todo_cycle("# x\n", Dialect::Md, 0).is_empty());
}

// ---- the editor's round trip ----

/// Every edit kind's edits for a text (positions: its start and its first heading), none included.
fn edit_kinds(text: &str, d: Dialect) -> Vec<(String, Vec<TextEdit>)> {
    let mut ats = vec![("top", 0)];
    if let Some(h) = text.find("\n*").map(|i| i + 1) {
        ats.push(("heading", h));
    }
    let mut out = vec![("none".to_string(), Vec::new())];
    for (name, at) in ats {
        let at_s = name;
        out.push((format!("ensure_id@{at_s}"), roamfile::ensure_id(text, d, at).0));
        for (k, v) in [(RoamKey::Alias, "New alias"), (RoamKey::Tag, "newtag"), (RoamKey::Ref, "https://new.example")] {
            out.push((format!("add {k:?}@{at_s}"), roamfile::add_value(text, d, at, k, v)));
            if let Some(first) = roamfile::values(text, d, at, k).first() {
                out.push((format!("remove {k:?}@{at_s}"), roamfile::remove_value(text, d, at, k, first)));
            }
        }
        out.push((format!("todo@{at_s}"), roamfile::todo_cycle(text, d, at)));
    }
    out
}

/// Ids made by an edit, as `ID`: an edit's new id differs between two runs.
fn ids_out(s: &str) -> String {
    let mut out = s.to_string();
    let b = s.as_bytes();
    let mut i = 0;
    while i + 36 <= b.len() {
        let w = &s.as_bytes()[i..i + 36];
        let uuid = w.iter().enumerate().all(|(k, c)| if [8, 13, 18, 23].contains(&k) { *c == b'-' } else { c.is_ascii_hexdigit() && !c.is_ascii_lowercase() });
        if uuid && !s[i..i + 36].starts_with(P) {
            out = out.replace(&s[i..i + 36], "ID");
        }
        i += 1;
    }
    out
}

#[test]
fn every_fixture_round_trips_through_the_editor() {
    let mut n = 0;
    for rel in fixture_notes() {
        let bytes = std::fs::read(fixtures().join(&rel)).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        let d = dialect_of(&rel);
        for (what, edits) in edit_kinds(&text, d) {
            let (mut doc, why) = textdoc_open(&bytes, d, true).unwrap();
            assert_eq!(why, ReadOnlyWhy::No, "{rel}");
            assert_eq!(doc.crlf, text.contains("\r\n"), "{rel}");
            // (the editor's text is the file's with \n line breaks: its edits are worked out on it)
            let doc_text = doc.buf.text().to_string();
            let doc_edits: Vec<TextEdit> = match what.split('@').next().unwrap() {
                "none" => Vec::new(),
                _ => edit_kinds(&doc_text, d).into_iter().find(|(w, _)| *w == what).map(|(_, e)| e).unwrap_or_default(),
            };
            if !doc_edits.is_empty() {
                assert!(textdoc_edits(&mut doc, &doc_edits, 1), "{rel} {what}");
            }
            let golden = apply(&text, &edits);
            let got = String::from_utf8(textdoc_bytes(&doc)).unwrap();
            assert_eq!(ids_out(&got), ids_out(&golden), "{rel} {what}");
            if what == "none" {
                assert_eq!(textdoc_bytes(&doc), bytes, "{rel}: a visit and save changes nothing");
            }
            n += 1;
        }
    }
    assert!(n > 60, "{n}");
    // the form-feed note (tests/roam_fixture.py's) opens read only: no edit goes in, its bytes stay
    let ff = format!(":PROPERTIES:\n:ID:       {}\n:END:\n#+title: Form feed\n\nA page break:\n\x0c\nafter it.\n", id("FF"));
    let (mut doc, why) = textdoc_open(ff.as_bytes(), Dialect::Org, true).unwrap();
    assert_eq!(why, ReadOnlyWhy::Controls);
    let e = roamfile::add_value(&ff, Dialect::Org, 0, RoamKey::Alias, "x");
    assert!(!e.is_empty() && !textdoc_edits(&mut doc, &e, 1));
    assert_eq!(textdoc_bytes(&doc).len(), ff.len() - 1, "the doc shows the text without its form feed");
    assert_eq!(roamfile::parse("f.org", &ff, Dialect::Org, 0).nodes[0].title, "Form feed");
}

// ---- ids, names, templates, dailies ----

#[test]
fn ids_are_uppercase_uuids_and_slugs_are_org_roams() {
    let mut seen = std::collections::HashSet::new();
    for _ in 0..500 {
        let i = roam_new_id();
        let b = i.as_bytes();
        assert!(i.len() == 36 && b[8] == b'-' && b[13] == b'-' && b[18] == b'-' && b[23] == b'-' && b[14] == b'4' && b"89AB".contains(&b[19]), "{i}");
        assert!(i.bytes().all(|c| c == b'-' || c.is_ascii_digit() || c.is_ascii_uppercase()));
        assert!(seen.insert(i));
    }
    for (t, want) in [
        ("Mąka", "mąka"),
        ("Łódź", "łodz"),
        ("Йога", "иога"),
        ("Café", "cafe"),
        ("ブラウニー", "ブラウニー"),
        ("Ελληνικά", "ελληνικα"),
        ("  Waves!! 2 ", "waves_2"),
        ("N A V I P A L E T T E", "n_a_v_i_p_a_l_e_t_t_e"),
        ("日本語のノート", "日本語のノート"),
    ] {
        assert_eq!(roam_slug(t), want, "{t}");
    }
    assert_eq!(roamid::stamp_name(0, "x", "org").len(), "19700101000000-x.org".len());
}

#[test]
fn templates_write_their_exact_bytes() {
    let r = root("templates");
    let today = roamid::ymd_of(sys_wall_clock());
    let c = roam_create(&NewNode { title: "Waves".into(), ..Default::default() }).unwrap();
    let date = &c.rel[..8];
    let ymd = format!("{}-{}-{}", &date[..4], &date[4..6], &date[6..8]);
    assert!(ymd == today || ymd >= today, "{ymd} {today}");
    assert_eq!(c.text, format!(":PROPERTIES:\n:ID:       {}\n:END:\n#+title: Waves\n#+date: {ymd}\n\n", c.id));
    assert_eq!((c.caret, std::fs::read_to_string(&c.path).unwrap()), (c.text.len(), c.text.clone()));
    let m = roam_create(&NewNode { title: "Md note".into(), template: Template::Markdown, ..Default::default() }).unwrap();
    assert!(m.rel.ends_with("-md_note.md"), "{}", m.rel);
    let ymd = roamid::ymd_of(sys_wall_clock());
    assert!(m.text == format!("---\nid: {}\ntitle: Md note\ndate: {ymd}\n---\n\n", m.id) || m.text.starts_with(&format!("---\nid: {}\ntitle: Md note\ndate: ", m.id)));
    assert_eq!(m.caret, m.text.len());
    let fields = vec![("song".to_string(), "Blue Song".to_string()), ("artist".to_string(), "The Band".to_string()), ("transcriber".to_string(), String::new())];
    let cc = roam_create(&NewNode { title: String::new(), template: Template::ChordChart, fields, page: None }).unwrap();
    assert!(cc.rel.ends_with("-the_band_blue_song.org"), "{}", cc.rel);
    let head = format!(":PROPERTIES:\n:ID:       {}\n:END:\n#+title: The Band - Blue Song\n#+CHART_NAME: Blue Song\n#+COMPOSER: The Band\n#+TRANSCRIBER: \n\n* Intro\n\n", cc.id);
    assert_eq!(cc.text, format!("{head}\n\n* A\n\n\n\n* B\n\n"));
    assert_eq!(cc.caret, head.len());
    let page = Some(("0a1b2c3d".to_string(), 12, "Physics / Waves".to_string()));
    let fp = roam_create(&NewNode { title: "From a page".into(), template: Template::FromPage, page, ..Default::default() }).unwrap();
    assert!(fp.text.starts_with(&format!(":PROPERTIES:\n:ID:       {}\n:END:\n#+title: From a page\n#+date: ", fp.id)));
    assert!(fp.text.ends_with("\n\n\nFrom [[grimoire:n:0a1b2c3d:p12][Physics / Waves]]\n\n"));
    // (every new node is indexed at once)
    for x in [&c, &m, &cc, &fp] {
        assert!(roam_node(&x.id).is_some(), "{}", x.rel);
    }
    assert_eq!(roam_title_of(&cc.id).as_deref(), Some("The Band - Blue Song"));
    let _ = std::fs::remove_dir_all(&r);
}

// A Markdown note with no ID is no node, but the notebook pages it links to list it, by its file (issue #405): from the
// notes as read, from what a save told, and from the cache.
#[test]
fn a_note_with_no_id_is_listed_by_the_pages_it_links_to() {
    let r = root("plainlinks");
    std::fs::create_dir_all(r.join("notes/trips")).unwrap();
    std::fs::write(r.join("notes/trips/Pier.md"), "See [one](grimoire:n:Shore:p2), [again](grimoire:n:Shore:p2) and [note](id:N1).\n```\n[code](grimoire:n:Shore:p3)\n```\n").unwrap();
    std::fs::write(r.join("notes/n.org"), ":PROPERTIES:\n:ID: N1\n:END:\n#+title: Named\n").unwrap();
    assert!(roam_sync_now(5000));
    let from = |pid: u32| roam_page_backlinks("Shore", pid).into_iter().map(|n| (n.id, n.title, n.file)).collect::<Vec<_>>();
    let pier = (String::new(), "trips/Pier".to_string(), "trips/Pier.md".to_string());
    assert_eq!((from(2), from(3)), (vec![pier.clone()], vec![]));
    assert!(roam_backlinks("N1").is_empty(), "a node's backlinks are nodes and pages, as in Emacs");
    assert_eq!(roam_unnamed(), ["trips/Pier.md"]);
    roam_note_saved("trips/Pier.md", "Now [three](grimoire:n:Shore:p3).\n");
    assert_eq!((from(2), from(3)), (vec![], vec![pier]));
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn a_daily_is_made_once_then_found() {
    let r = root("daily");
    assert_eq!(roam_daily((2026, 12, 12), false), Err(RoamErr::NotFound));
    let d = roam_daily((2026, 12, 12), true).unwrap();
    assert_eq!(d.rel, "daily/2026-12-12.org");
    assert_eq!(d.text, format!(":PROPERTIES:\n:ID:       {}\n:END:\n#+title: 2026-12-12\n", d.id));
    assert_eq!(d.caret, d.text.len());
    let again = roam_daily((2026, 12, 12), true).unwrap();
    assert_eq!((again.id.as_str(), again.text.as_str(), again.path.as_str()), (d.id.as_str(), d.text.as_str(), d.path.as_str()));
    assert_eq!(roam_daily((2026, 12, 12), false).unwrap().id, d.id);
    assert_eq!(roam_title_of(&d.id).as_deref(), Some("2026-12-12"));
    assert_eq!(roam_create(&NewNode { title: "2026-12-12".into(), template: Template::Daily, ..Default::default() }), Err(RoamErr::Exists));
    let n = roam_create(&NewNode { title: "2026-12-13".into(), template: Template::Daily, ..Default::default() }).unwrap();
    assert_eq!(n.rel, "daily/2026-12-13.org");
    assert_eq!(roam_daily((2026, 13, 1), true), Err(RoamErr::BadName));
    // (a daily folder that is a link is never written through)
    let r2 = root("dailylink");
    std::os::unix::fs::symlink(r.join("notes/daily"), r2.join("notes/daily")).unwrap();
    assert_eq!(roam_daily((2026, 12, 14), true), Err(RoamErr::NoFolder));
    assert!(!r.join("notes/daily/2026-12-14.org").exists());
    let _ = std::fs::remove_dir_all(&r);
    let _ = std::fs::remove_dir_all(&r2);
}

// ---- the index ----

#[test]
fn the_fixture_notes_are_indexed_and_never_changed() {
    let r = fixture_root("fixture");
    let before = tree_bytes(&r.join("notes"));
    assert!(roam_sync_now(30_000));
    assert!(roam_complete());
    assert_eq!(tree_bytes(&r.join("notes")), before, "indexing never changes a note");
    let files: Vec<String> = roam_files().into_iter().map(|f| f.0).collect();
    let mut want = fixture_notes();
    let mut got = files.clone();
    want.sort();
    got.sort();
    assert_eq!(got, want);
    assert_eq!(roam_progress(), (14, 14));
    let mut s = String::new();
    assert_eq!(roam_probe("nodes", &mut s, 64), 0);
    assert_eq!(s, "17");
    assert_eq!(roam_skipped(), [(RoamSkip::Name, ".hidden".to_string())], "the auto-save file is left out without a word");
    // what each fixture shows
    let w = roam_node(&id("A")).unwrap();
    assert_eq!((w.title.as_str(), w.tags.clone()), ("Waves", vec!["physics".to_string(), "waves".into()]));
    let i = roam_node(&id("A1")).unwrap();
    assert_eq!((i.aliases.clone(), i.refs.clone(), i.level), (vec!["Alias with spaces".to_string(), "alias2".into()], vec!["https://example.org".to_string(), "@key".into()], 1));
    assert_eq!(roam_node(&id("A2")), None, "ROAM_EXCLUDE");
    assert_eq!(roam_title_of(&id("D")).as_deref(), Some("日本語のノート"));
    assert_eq!(roam_node(&id("D1")).unwrap().tags, ["日本語", "タグ"]);
    assert_eq!(roam_title_of(&id("E1")).as_deref(), Some("Check line endings"));
    let f1 = roam_node(&id("F1")).unwrap();
    assert_eq!((f1.title.as_str(), f1.olp.clone(), f1.tags.clone()), ("Ship the parser", vec!["Projects".to_string()], vec!["outline".to_string(), "work".into(), "code".into()]));
    assert_eq!(roam_node(&id("11")).unwrap().file, "posts/20261201110000-a_post.org");
    assert_eq!(roam_node(&id("12")).unwrap().file, "daily/2026-12-01.org");
    let m1 = roam_node(&id("13")).unwrap();
    assert_eq!((m1.dialect, m1.aliases.clone(), m1.tags.clone()), (Dialect::Md, vec!["Md alias".to_string(), "Another one".into()], vec!["a".to_string(), "b".into()]));
    assert_eq!(roam_resolve_title("Markdown two").unwrap().id, id("14"));
    assert_eq!(roam_resolve_title("Md alias").unwrap().id, id("13"));
    assert_eq!(roam_resolve_title("Alias  with\tspaces").unwrap().id, id("A1"), "white space folded");
    assert_eq!(roam_resolve_title(&id("B")).unwrap().title, "Standing waves", "then an id");
    // nearest enclosing node
    let waves = std::fs::read_to_string(r.join("notes/20261201090000-waves.org")).unwrap();
    assert_eq!(roam_node_at("20261201090000-waves.org", waves.find("More on beats").unwrap()).unwrap().id, id("A1"));
    assert_eq!(roam_node_at("20261201090000-waves.org", waves.find("An excluded").unwrap()).unwrap().id, id("A"));
    assert_eq!(roam_node_at("20261201101500-no_id.org", 30), None);
    // backlinks, reflinks, page links
    let back: Vec<(String, String)> = roam_backlinks(&id("A"))
        .into_iter()
        .map(|b| match b {
            Backlink::Node { src, .. } => (src.id, src.title),
            Backlink::Page { notebook, .. } => (String::new(), notebook),
        })
        .collect();
    assert_eq!(
        back,
        [(id("E3"), "A comment line first".into()), (id("E3"), "A comment line first".into()), (id("E1"), "Check line endings".into()), (id("10"), "Links of all kinds".into()), (id("13"), "Markdown one".into()), (id("B"), "Standing waves".into()), (id("D1"), "見出し".into())]
    );
    assert_eq!(roam_backlinks(&id("14")).len(), 1, "a Markdown title link is a link");
    let refl: Vec<String> = roam_reflinks(&id("A1")).into_iter().filter_map(|b| if let Backlink::Node { src, .. } = b { Some(src.id) } else { None }).collect();
    assert_eq!(refl, [id("10"), id("C")]);
    assert_eq!(roam_page_backlinks("RoamBook", 1).into_iter().map(|n| n.id).collect::<Vec<_>>(), [id("C")]);
    let todos: Vec<(String, String)> = roam_todos().into_iter().map(|t| (t.file, t.keyword)).collect();
    assert_eq!(todos.len(), 7, "{todos:?}");
    // the graph: the nodes that link or are linked
    let g = roam_graph();
    let name = |i: u32| g.nodes[i as usize].0.clone();
    assert!(g.links.iter().any(|(a, to)| name(*a) == id("B") && *to == RoamGraphTo::Node(g.nodes.iter().position(|n| n.0 == id("A")).unwrap() as u32)));
    assert!(g.links.iter().any(|(a, to)| name(*a) == id("C") && matches!(to, RoamGraphTo::Page(nb, 1) if nb.as_str() == "RoamBook")));
    assert!(!g.nodes.iter().any(|n| n.0 == id("11")), "the post links only to a file");
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn the_cache_reads_back_what_it_wrote_and_a_bad_one_is_built_again() {
    let r = fixture_root("cache");
    let _settled = settled();
    assert!(roam_sync_now(30_000));
    let (files, books) = roamindex_snapshot();
    let path = r.join("roam-index.ini");
    let text = std::fs::read(&path).unwrap();
    assert!(text.starts_with(b"# Grimoire: notes' nodes and links for Grimacs (a cache: deleting it loses nothing)\nv=3\nfile="));
    let end = String::from_utf8_lossy(&text[text.len() - 21..]).into_owned();
    assert!(end.starts_with("end=") && end.ends_with('\n') && end[4..20].bytes().all(|c| c.is_ascii_hexdigit()), "{end}");
    assert_eq!(roamindex_parse(&text), Some((files.clone(), books.clone())));
    assert_eq!(roamindex_text(&files, &books).as_bytes(), &text[..]);
    // a new thread's state: the cache read once, then no note read when nothing changed
    let root_s = r.to_str().unwrap().to_string();
    let (reads, same) = std::thread::spawn(move || {
        let _settled = settled();
        store_init(&root_s);
        let n = roam_node(&id("A")).map(|n| n.title);
        let before = roamindex_reads();
        while roam_step() {}
        (roamindex_reads() - before, n)
    })
    .join()
    .unwrap();
    assert_eq!((reads, same.as_deref()), (0, Some("Waves")));
    // a cache that does not read is built again: corrupt, torn (a byte changed, its end cut), another version (the
    // older v=1 too), too big
    let torn = {
        let mut b = text.clone();
        let at = b.len() / 2;
        b[at] ^= 0x20;
        b
    };
    let cut = text[..text.len() - 1].to_vec();
    let v1 = roamindex_resealed(&String::from_utf8(text.clone()).unwrap().replacen("v=3", "v=2", 1)).into_bytes();
    let v3 = roamindex_resealed(&String::from_utf8(text.clone()).unwrap().replacen("v=3", "v=4", 1)).into_bytes();
    for bad in [b"garbage\n".to_vec(), torn, cut, v1, v3, {
        let mut b = text.clone();
        b.extend(std::iter::repeat_n(b'#', ROAM_INDEX_FILE_MAX));
        b
    }] {
        std::fs::write(&path, &bad).unwrap();
        let root_s = r.to_str().unwrap().to_string();
        let ok = std::thread::spawn(move || {
            let _settled = settled();
            store_init(&root_s);
            roam_sync_now(30_000) && roam_title_of(&id("B")).as_deref() == Some("Standing waves")
        })
        .join()
        .unwrap();
        assert!(ok);
        assert_eq!(std::fs::read(&path).unwrap(), text, "built again, the same");
    }
    // strictness (each change sealed again: the line is what fails, not the checksum)
    let t = String::from_utf8(text).unwrap();
    assert_eq!(roamindex_parse(roamindex_resealed(&t).as_bytes()), Some((files.clone(), books.clone())));
    for (from, to) in [("node=0,0,", "node=0,5,"), ("file=", "fil="), ("\nlink=", "\nlink=x"), ("\ntodo=", "\ntodo=1,"), ("\nalias=", "\nalias=NOPE")] {
        assert_eq!(roamindex_parse(roamindex_resealed(&t.replacen(from, to, 1)).as_bytes()), None, "{from} -> {to}");
    }
    assert_eq!(roamindex_parse(roamindex_resealed(&t.replace('\n', "\r\n")).as_bytes()), None);
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn a_step_reads_one_file_and_finds_what_changed() {
    let r = root("steps");
    let notes = r.join("notes");
    std::fs::create_dir_all(notes.join("sub/deeper")).unwrap();
    for k in 0..40 {
        std::fs::write(notes.join(format!("sub/n{k:02}.org")), format!(":PROPERTIES:\n:ID: S{k}\n:END:\n#+title: Note {k}\n")).unwrap();
    }
    std::fs::write(notes.join("sub/deeper/d.md"), "---\nid: MD\ntitle: Deep\n---\n").unwrap();
    std::fs::write(notes.join("top.org"), ":PROPERTIES:\n:ID: TOP\n:END:\n#+title: Top\n").unwrap();
    std::fs::write(notes.join("sub/bad\\name.org"), "x").unwrap();
    std::fs::write(notes.join("sub/#n00.org#"), "x").unwrap();
    std::fs::write(notes.join("sub/.#n00.org"), "x").unwrap();
    std::fs::create_dir_all(notes.join(".git")).unwrap();
    std::fs::write(notes.join("big.org"), vec![b'x'; 256 * 1024 + 1]).unwrap();
    std::os::unix::fs::symlink("top.org", notes.join("link.org")).unwrap();
    let _settled = settled();
    // the first step loads (no cache: the top of notes read at once), then one file read per step at most
    assert_eq!(roam_title_of("TOP").as_deref(), Some("Top"));
    assert_eq!(roam_title_of("S1"), None);
    assert!(!roam_complete());
    let mut steps = 0;
    loop {
        let before = roamindex_reads();
        let more = roam_step();
        assert!(roamindex_reads() - before <= 1, "step {steps}");
        steps += 1;
        if !more {
            break;
        }
    }
    assert!(steps >= 41, "{steps}");
    assert!(roam_complete());
    assert_eq!(roam_title_of("S39").as_deref(), Some("Note 39"));
    assert_eq!(roam_title_of("MD").as_deref(), Some("Deep"));
    let mut sk = roam_skipped();
    sk.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(sk, [(RoamSkip::Name, ".git".into()), (RoamSkip::TooBig, "big.org".into()), (RoamSkip::NotRegular, "link.org".into()), (RoamSkip::Name, "sub/bad\\name.org".into())]);
    let g = roam_generation();
    // nothing changed: a new pass reads nothing and the generation stays
    roam_revalidate();
    let before = roamindex_reads();
    while roam_step() {}
    assert_eq!((roamindex_reads() - before, roam_generation()), (0, g));
    // a changed file read again, a removed one dropped
    std::fs::write(notes.join("sub/n05.org"), ":PROPERTIES:\n:ID: S5\n:END:\n#+title: Five, changed\n").unwrap();
    std::fs::remove_file(notes.join("sub/n06.org")).unwrap();
    roam_revalidate();
    let before = roamindex_reads();
    while roam_step() {}
    assert_eq!(roamindex_reads() - before, 1);
    assert_eq!(roam_title_of("S5").as_deref(), Some("Five, changed"));
    assert_eq!(roam_node("S6"), None);
    assert!(roam_generation() != g);
    // the same bytes written again: read again, but nothing changed for the generation
    let g = roam_generation();
    let n07 = notes.join("sub/n07.org");
    let was = std::fs::metadata(&n07).unwrap().modified().unwrap();
    std::fs::write(&n07, ":PROPERTIES:\n:ID: S7\n:END:\n#+title: Note 7\n").unwrap();
    std::fs::File::options().write(true).open(&n07).unwrap().set_modified(was).unwrap();
    roam_revalidate();
    while roam_step() {}
    assert_eq!(roam_generation(), g);
    // a saved note indexed at once, a removed one forgotten at once
    roam_note_saved("sub/n08.org", ":PROPERTIES:\n:ID: S8\n:END:\n#+title: Eight now\n");
    assert_eq!(roam_title_of("S8").as_deref(), Some("Eight now"));
    assert!(roam_generation() != g);
    roam_note_gone("sub/n09.org");
    assert_eq!(roam_node("S9"), None);
    roam_note_saved("../out.org", "x");
    assert!(roam_files().iter().all(|f| !f.0.contains("out")));
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn page_links_come_from_links_ini() {
    let r = fixture_root("pages");
    let book = r.join("notebooks/RoamBook");
    std::fs::create_dir_all(&book).unwrap();
    std::fs::write(book.join("notebook.ini"), "name=Field notes\nfolder=\npaper=4\ncreated=1\nmodified=1\nlast_page=0\nnext_page_id=3\npage_w=1860\npage_h=2480\npages=1,2\n").unwrap();
    std::fs::write(book.join("nav.ini"), "name.1=Sketch\n").unwrap();
    // (the id: line after the notebook's own link and areas, its seed in capitals: as an older version writes it back)
    std::fs::write(
        book.join("links.ini"),
        format!("link.1=00000001,p2\narea.1=00000001,300,500,400,200\nlink.1=0000000A,id:{}\narea.1=0000000A,300,900,400,200\nlink.2=3,id:{}\nlink.2=3,p1\n", id("B"), id("C")),
    )
    .unwrap();
    assert!(roam_sync_now(30_000));
    let mut s = String::new();
    roam_probe("pagelinks", &mut s, 64);
    assert_eq!(s, "1", "a later line for the same link wins");
    let pages: Vec<Backlink> = roam_backlinks(&id("B")).into_iter().filter(|b| matches!(b, Backlink::Page { .. })).collect();
    assert_eq!(pages, [Backlink::Page { nb: "RoamBook".into(), notebook: "Field notes".into(), pid: 1, number: 1, name: "Sketch".into() }]);
    assert_eq!(roamindex_book_links(b"link.7=ff,id:X1\nlink.7=ff,id:X2\nlink.8=1,id:\nlink.9=1,ID:X\nlink.4=12345678,id:Y\n"), [(4, "Y".to_string()), (7, "X2".to_string())]);
    // a save tells the index at once; the generation moves only when the links changed
    let g = roam_generation();
    roam_page_links_saved("RoamBook", &[(1, format!("id:{}", id("B")))]);
    assert_eq!(roam_generation(), g);
    roam_page_links_saved("RoamBook", &[(2, format!("id:{}", id("A")))]);
    assert!(roam_generation() != g);
    assert_eq!(roam_backlinks(&id("A")).iter().filter(|b| matches!(b, Backlink::Page { .. })).count(), 1);
    let text = roam_backlinks_text(&id("A")).unwrap();
    assert!(text.ends_with("\nPages:\n\n[[grimoire:n:RoamBook:p2][Field notes, page 2]]\n"), "{text}");
    // a notebook gone: its links go at the end of the next pass
    std::fs::remove_dir_all(&book).unwrap();
    roam_revalidate();
    while roam_step() {}
    roam_probe("pagelinks", &mut s, 64);
    assert_eq!(s, "0");
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn caps_leave_the_rest_out() {
    let r = root("caps");
    let notes = r.join("notes");
    std::fs::create_dir_all(notes.join("f")).unwrap();
    for k in 0..=ROAM_FILES_MAX {
        std::fs::write(notes.join(format!("f/{k:05}.org")), "").unwrap();
    }
    assert!(roam_sync_now(120_000));
    assert_eq!(roam_files().len(), ROAM_FILES_MAX);
    assert!(roam_skipped().contains(&(RoamSkip::PastCap, format!("f/{:05}.org", ROAM_FILES_MAX))));
    std::fs::remove_dir_all(notes.join("f")).unwrap();
    // nodes: 11 files of 2000 headings each; the eleventh left out whole
    std::fs::create_dir_all(notes.join("n")).unwrap();
    for f in 0..11 {
        let mut t = String::new();
        for k in 0..2000 {
            t.push_str(&format!("* H\n:PROPERTIES:\n:ID: N{f}-{k}\n:END:\n"));
        }
        std::fs::write(notes.join(format!("n/{f:02}.org")), t).unwrap();
    }
    // links: 3 files of 20000 links; the third cut at the cap
    std::fs::create_dir_all(notes.join("l")).unwrap();
    for f in 0..3 {
        let mut t = format!(":PROPERTIES:\n:ID: L{f}\n:END:\n");
        for _ in 0..200 {
            t.push_str(&"[[id:N0-0]] ".repeat(100));
            t.push('\n');
        }
        std::fs::write(notes.join(format!("l/{f}.org")), t).unwrap();
    }
    roam_revalidate();
    assert!(roam_sync_now(120_000));
    let mut s = String::new();
    roam_probe("nodes", &mut s, 64);
    assert_eq!(s, (ROAM_NODES_MAX + 3 - 2000).to_string(), "files go in by path: l/ (3 nodes) then n/00 .. n/08; n/09 and n/10 left out");
    roam_probe("links", &mut s, 64);
    assert_eq!(s, ROAM_LINKS_MAX.to_string());
    let sk = roam_skipped();
    assert!(sk.contains(&(RoamSkip::PastCap, "l/2.org".into())) && sk.contains(&(RoamSkip::PastCap, "n/10.org".into())), "{sk:?}");
    // page links: two notebooks of 10001 each; the second cut
    for nb in ["P1", "P2"] {
        let book = r.join("notebooks").join(nb);
        std::fs::create_dir_all(&book).unwrap();
        std::fs::write(book.join("notebook.ini"), "name=P\nfolder=\npaper=4\ncreated=1\nmodified=1\nlast_page=0\nnext_page_id=2\npage_w=1860\npage_h=2480\npages=1\n").unwrap();
        let mut t = String::new();
        for k in 1..=10001 {
            t.push_str(&format!("link.{k}=1,id:N0-0\n"));
        }
        std::fs::write(book.join("links.ini"), t).unwrap();
    }
    roam_revalidate();
    assert!(roam_sync_now(120_000));
    roam_probe("pagelinks", &mut s, 64);
    assert_eq!(s, ROAM_PAGE_LINKS_MAX.to_string());
    // the cache holds what memory holds, and reads back
    let (files, books) = roamindex_snapshot();
    assert_eq!(roamindex_parse(&std::fs::read(r.join("roam-index.ini")).unwrap()), Some((files, books)));
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn candidates_are_ranked_and_an_empty_query_lists_them_all() {
    let r = root("cands");
    let notes = r.join("notes");
    let w = |n: &str, t: &str, age: u64| {
        std::fs::write(notes.join(n), t).unwrap();
        set_age(&notes.join(n), age);
    };
    w("old.org", ":PROPERTIES:\n:ID: A\n:ROAM_ALIASES: \"Old waves\"\n:END:\n#+title: Waves of old\n* Wave heading\n:PROPERTIES:\n:ID: A2\n:END:\n", 300);
    w("mid.md", "---\nid: B\ntitle: Standing waves\n---\n", 200);
    w("new.org", ":PROPERTIES:\n:ID: C\n:END:\n#+title: Optics\n", 100);
    let texts = |q: &str, pages: bool| roam_candidates(q, pages).into_iter().map(|c| c.text).collect::<Vec<_>>();
    assert_eq!(texts("", false), ["Optics", "Standing waves", "Waves of old", "Old waves", "Wave heading"]);
    assert_eq!(texts("  ", false), texts("", false));
    assert_eq!(texts("wav", false), ["Waves of old", "Wave heading", "Standing waves", "Old waves"]);
    assert!(texts("zzz", false).is_empty());
    let c = roam_candidates("old w", false);
    assert_eq!(c[0].kind, CandidateKind::Node { id: "A".into(), alias: true });
    // with pages: a notebook's named pages after the nodes, "Notebook / Name"
    let book = r.join("notebooks/NB1");
    std::fs::create_dir_all(&book).unwrap();
    std::fs::write(book.join("notebook.ini"), "name=Lab book\nfolder=\npaper=4\ncreated=1\nmodified=1\nlast_page=0\nnext_page_id=3\npage_w=1860\npage_h=2480\npages=1,2\n").unwrap();
    std::fs::write(book.join("nav.ini"), "name.2=Wave tank\n").unwrap();
    while grimoire::libindex::libindex_step() {}
    let all = roam_candidates("", true);
    assert_eq!(all.last().map(|c| (c.text.as_str(), &c.kind)), Some(("Lab book / Wave tank", &CandidateKind::Page { nb: "NB1".into(), pid: 2 })));
    assert_eq!(texts("tank", true), ["Lab book / Wave tank"]);
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn the_backlinks_texts_are_their_goldens() {
    let r = fixture_root("texts");
    assert!(roam_sync_now(30_000));
    let text = roam_backlinks_text(&id("B")).unwrap();
    let want = format!(
        "Standing waves\n\nBacklinks:\n\n\
[[id:{A1}][Interference]] (Interference > Beats)\nMore on beats, and back to [[id:{B}]].\n\n\
[[id:{G}][Links of all kinds]] (See Optics in a heading)\n#+begin_quote\nQuoted [[id:{B}][Standing waves]].\n#+end_quote\n| cell | [[id:{A}][Waves]] |\n\
A file link [[file:20261201090000-waves.org::*Interference][Interference]].\nA web link [[https://example.org][Example]] and a missing node [[id:{X}][Gone]].\n\n\
[[id:{F1}][Ship the parser]] (Projects > Ship the parser)\nParser notes linking [[id:{B}][Standing waves]].\n\n\
[[id:{A}][Waves]] (Top)\nWaves carry energy. See [[id:{B}][Standing waves]].\n",
        A = id("A"),
        A1 = id("A1"),
        B = id("B"),
        F1 = id("F1"),
        G = id("10"),
        X = id("99")
    );
    assert_eq!(text, want);
    let text = roam_backlinks_text(&id("A1")).unwrap();
    assert!(text.starts_with("Interference\n\nReflinks:\n\n"), "{text}");
    assert!(text.contains(&format!("[[id:{}][Optics]] (Top)\nSee https://example.org for light", id("C"))));
    assert_eq!(roam_backlinks_text("NOPE"), None);
    let _ = std::fs::remove_dir_all(&r);
}

/// The TSV tools/roam_emacs_check.sh compares with org-roam's: run by it, with ROAM_DUMP_DIR a copy of the fixture
/// notes (ROAM_DUMP_OUT the file to write; ROAM_DUMP_MD=1 to keep `.md` files too).
#[test]
#[ignore]
fn roam_dump() {
    let Ok(dir) = std::env::var("ROAM_DUMP_DIR") else { return };
    let md = std::env::var("ROAM_DUMP_MD").is_ok_and(|v| v == "1");
    let r = root("dump");
    copy_tree(Path::new(&dir), &r.join("notes"));
    assert!(roam_sync_now(60_000));
    let (files, _) = roamindex_snapshot();
    let mut rows = Vec::new();
    for f in files.iter().filter(|f| md || f.dialect == Dialect::Org) {
        for n in &f.nodes {
            rows.push(format!("node\t{}\t{}\t{}\t{}", n.id, n.title, n.file, n.level));
            rows.extend(n.aliases.iter().map(|a| format!("alias\t{}\t{a}", n.id)));
            rows.extend(n.tags.iter().map(|t| format!("tag\t{}\t{t}", n.id)));
            rows.extend(n.refs.iter().map(|x| format!("ref\t{}\t{x}", n.id)));
        }
        for l in f.links.iter().filter(|l| l.kind == b'n') {
            if let Some(src) = &l.src {
                rows.push(format!("link\t{src}\t{}", l.target));
            }
        }
    }
    rows.sort();
    let out: String = rows.iter().map(|r| format!("{r}\n")).collect();
    match std::env::var("ROAM_DUMP_OUT") {
        Ok(p) => std::fs::write(p, out).unwrap(),
        Err(_) => print!("{out}"),
    }
    // (the copy indexed is never changed)
    assert_eq!(tree_bytes(&r.join("notes")), tree_bytes(Path::new(&dir)));
    let _ = std::fs::remove_dir_all(&r);
}
