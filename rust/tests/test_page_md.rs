// Not a port of a C test: the typed text of a notebook as Markdown (pagemd.rs, docs/FORMAT.md "The Markdown of a
// notebook", issue #405), as Share, its ZIPs and grimoire-export write it.
//
// - The notebook's name, a heading for each page with text, the text as it is typed, a link to a page of the notebook to
//   its heading.
// - In a ZIP each page with text has its picture's link, and a link to a page without text goes to its picture.
// - A notebook where nothing is typed has none: no entry in its ZIP, no file from the tool.
use grimoire::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const DPI: f32 = 72.0;

fn book(name: &str, pages: &[(&str, &[(i32, &str)])]) -> NotebookInfo {
    let mut nb = NotebookInfo::default();
    assert_eq!(store_create(name, "", PAPER_BLANK, &mut nb), 0);
    let mut nav = Nav::default();
    for i in 1..pages.len() {
        assert_eq!(store_add_page(&mut nb, i as i32, PAPER_BLANK), 0);
    }
    assert_eq!(nav_load(nb.id.as_str(), &mut nav), 0);
    for (i, (called, boxes)) in pages.iter().enumerate() {
        let mut p = page_new(1860, 2480, PAPER_BLANK);
        for &(y, text) in *boxes {
            let text = text.replace("{nb}", nb.id.as_str());
            page_text_set(&mut p, TextBox { x: 100 * T16, y: y * T16, w: 1200 * T16, text, ..Default::default() }, 300.0).unwrap();
        }
        assert_eq!(store_save_page(&nb, i as i32, &p), 0);
        if !called.is_empty() {
            assert_eq!(nav_set_name(&mut nav, nb.page_ids[i], called), 0);
        }
    }
    assert_eq!(nav_save(nb.id.as_str(), &mut nav, &nb), 0);
    let mut b = NotebookInfo::default();
    assert_eq!(store_load_info(nb.id.as_str(), &mut b), 0);
    b
}

fn unzipped(root: &Path, zip: &[u8], entry: &str) -> Option<String> {
    let file = root.join("one.zip");
    std::fs::write(&file, zip).unwrap();
    assert!(Command::new("unzip").arg("-tq").arg(&file).output().unwrap().status.success());
    let o = Command::new("unzip").arg("-p").arg(&file).arg(entry).output().unwrap();
    o.status.success().then(|| String::from_utf8(o.stdout).unwrap())
}

fn zip_of(nb: &NotebookInfo) -> Vec<u8> {
    let mut b = Buf::default();
    assert_eq!(export_notebook_zip_to(nb, DPI, &mut BufSink(&mut b)), 0);
    b.data
}

#[test]
fn test_page_md() {
    let root = PathBuf::from(std::env::var("GRIMOIRE_TEST_TMP").unwrap_or_else(|_| std::env::temp_dir().to_string_lossy().into_owned())).join(format!("page-md-{}", std::process::id()));
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    assert_eq!(store_init(data.to_str().unwrap()), 0);
    store_set_device(300.0, 1860, 2480);
    let nb = book(
        "Tides *north*",
        &[
            ("", &[(900, "Below: [the pier](grimoire:n:{nb}:p3), [an empty page](grimoire:n:{nb}:p2),\n[here](grimoire:n:{nb}:p1) and [[Waves]]"), (100, "# Week 1\n- [x] sails\n**ropes** at [the shop](https://shop.example)\n")]),
            ("", &[]),
            ("The pier, 2", &[(100, "\nsee [another notebook](grimoire:n:AB12:p3)\n```\nleft open")]),
            ("The pier 2", &[(100, "Gr\u{fc}\u{df}e")]),
        ],
    );
    let id = nb.id.as_str().to_string();
    assert_eq!(nb.page_ids, [1, 2, 3, 4]);
    let want = "# Tides \\*north\\*\n\
        \n## Page 1\n\
        \n# Week 1\n- [x] sails\n**ropes** at [the shop](https://shop.example)\n\
        \nBelow: [the pier](#the-pier-2), [an empty page](grimoire:n:{nb}:p2),\n[here](#page-1) and [[Waves]]\n\
        \n## The pier, 2\n\
        \nsee [another notebook](grimoire:n:AB12:p3)\n```\nleft open\n```\n\
        \n## The pier 2\n\
        \nGr\u{fc}\u{df}e\n"
        .replace("{nb}", &id);
    assert_eq!(notebook_md(&nb, false).as_deref(), Some(want.as_str()));

    // in its ZIP the pages' pictures are beside it, by the names the ZIP gives them
    let zip = zip_of(&nb);
    let mut safe = String::new();
    export_safe_name(nb.name.as_str(), &mut safe, STORE_NAME_LEN);
    let md = unzipped(&root, &zip, &format!("{}/{0}.md", safe.replace('*', "?"))).expect("an entry beside the PDF");
    let with = want
        .replace("## Page 1\n", "## Page 1\n\n[page-001.png](page-001.png)\n")
        .replace("## The pier, 2\n", "## The pier, 2\n\n[page-003.png](page-003.png)\n")
        .replace("## The pier 2\n", "## The pier 2\n\n[page-004.png](page-004.png)\n")
        .replace(&format!("(grimoire:n:{id}:p2)"), "(page-002.png)");
    assert_eq!(md, with);
    for png in ["page-001.png", "page-002.png", "page-004.png"] {
        assert!(zip.windows(png.len()).any(|w| w == png.as_bytes()), "{png}");
    }
    // a folder's ZIP has no pictures, so none is named
    let mut all = Buf::default();
    assert_eq!(export_folder_zip_to("", DPI, &mut BufSink(&mut all)), 0);
    assert_eq!(unzipped(&root, &all.data, "*.md").as_deref(), Some(want.as_str()));

    // where nothing is typed there is none
    let plain = book("Plain", &[("", &[]), ("Named", &[])]);
    assert_eq!(notebook_md(&plain, true), None);
    assert!(!zip_of(&plain).windows(3).any(|w| w == b".md"));

    // the tool writes it beside the PDF, when asked
    let out = root.join("out");
    for (arg, there) in [("--force", false), ("--md", true)] {
        let o = Command::new(env!("CARGO_BIN_EXE_grimoire-export")).args([arg, "--force"]).arg(&data).arg(&out).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(out.join(format!("{safe}.pdf")).exists() && out.join("Plain.pdf").exists());
        assert_eq!(std::fs::read_to_string(out.join(format!("{safe}.md"))).ok(), there.then(|| want.clone()));
        assert!(!out.join("Plain.md").exists());
    }
    let _ = std::fs::remove_dir_all(&root);
}
