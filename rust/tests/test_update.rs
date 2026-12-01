// test_update.c: Settings > Updates' pure parts: versions as KPM orders them (as tools/kpm-package.py
// encodes them), the newest Grimoire in `kpm search grimoire`'s output, and the request file. And the
// release feed's (update.rs): its answer read for each branch, the notes' first lines, the day's answer.
mod testlib;
use grimoire::prelude::*;
use testlib::*;

fn versions_order_as_kpm_orders_them() {
    let mut k = [0u32; 3];
    check!(update_version_key("2.0.0-beta.5", &mut k) && k[0] == 2 && k[1] == 0 && k[2] == 1005);
    check!(update_version_key("2.0.0-rc.1", &mut k) && k[2] == 5001);
    check!(update_version_key("2.0.0", &mut k) && k[2] == 9999);
    check!(update_version_key("2.0.1", &mut k) && k[2] == 19999);
    check!(update_version_key("1.2.0", &mut k) && k[0] == 1 && k[1] == 2 && k[2] == 9999);
    check!(!update_version_key("2.0", &mut k) && !update_version_key("2.0.0-beta.01", &mut k));
    // 2.0.0-beta.0, the first public beta, is 2.0.1000, before beta.1 and every rc
    check!(update_version_key("2.0.0-beta.0", &mut k) && k == [2, 0, 1000]);
    check!(update_version_cmp("2.0.0-beta.0", "2.0.0-beta.1") < 0 && update_version_cmp("2.0.0-beta.0", "1.2.0") > 0);
    check!(!update_version_key("2.0.0-alpha.1", &mut k) && !update_version_key("2.0.0-beta.1000", &mut k) && !update_version_key("v2.0.0", &mut k));
    // (The C also asks with NULL: Rust has no NULL string.)
    check!(!update_version_key("2.0.0 ", &mut k) && !update_version_key("", &mut k));
    check!(update_version_cmp("2.0.0-beta.4", "2.0.0-beta.5") < 0);
    check!(update_version_cmp("2.0.0-beta.9", "2.0.0-rc.1") < 0);
    check!(update_version_cmp("2.0.0-rc.3", "2.0.0") < 0);
    check!(update_version_cmp("2.0.0", "2.0.1-beta.1") < 0); // a hotfix's beta is newer than the release
    check!(update_version_cmp("2.0.1", "2.1.0-beta.1") < 0);
    check!(update_version_cmp("1.2.0", "2.0.0-beta.1") < 0);
    check!(update_version_cmp("2.0.0-beta.5", "2.0.0-beta.5") == 0);
    check!(update_version_cmp("junk", "1.0.0") < 0 && update_version_cmp("1.0.0", "junk") > 0);
    check!(update_is_prerelease("2.0.0-beta.5") && update_is_prerelease("2.0.0-rc.2") && !update_is_prerelease("2.0.0"));
}

fn the_newest_grimoire_in_kpms_search() {
    let mut v = String::new();
    // As KPM 0.2 prints it: an INFO line, then a line per package found, colour codes about.
    let out = "\x1b[32mFound 3 package(s) for grimoire:\x1b[0m\n\
               \x20 - grimoire (Grimoire): Handwriting notebooks for the jailbroken Kindle Scribe. 2.0.0-beta.4\r\n\
               \x1b[32m  - grimoire (Grimoire): Handwriting notebooks for the jailbroken Kindle Scribe. 2.0.0-beta.6\x1b[0m\n\
               \x20 - grimoire (Grimoire): Handwriting notebooks for the jailbroken Kindle Scribe. 1.2.0\n\
               \x20 - grimoire-tools (Grimoire tools): Not ours 9.9.9\n";
    check!(update_latest(out, &mut v) && v == "2.0.0-beta.6");
    check!(!update_latest("Could not find any packages for 'grimoire'\n", &mut v) && v.is_empty());
    check!(!update_latest("  - grimoire (Grimoire): a description with no version\n", &mut v));
    // (The C also asks with NULL: Rust has no NULL string.)
    check!(!update_latest("", &mut v));
}

fn the_request_is_written_for_the_launcher() {
    let path = format!("{}/grimoire-update-{}", tl_tmp(), std::process::id());
    let script = format!("{}/no-such-update.sh", tl_tmp());
    update_init(Some(&script), Some(&path));
    check!(!update_available() && !update_check(true)); // no script: no updates here
    check!(update_request(true) == 0);
    let text = read_file(&path);
    check!(text.as_deref() == Some(&b"preview\n"[..]));
    check!(update_request(false) == 0);
    let text = read_file(&path);
    check!(text.as_deref() == Some(&b"stable\n"[..]));
    let _ = std::fs::remove_file(&path);
}

// The release feed (update.rs): a forge's list of releases, trimmed from a real answer, with the hosts
// replaced (tests/release-curl, which the scenarios' stand-in for curl serves).
const NEWER: &[u8] = include_bytes!("../../tests/release-curl/newer.json");
const OLD: &[u8] = include_bytes!("../../tests/release-curl/old.json");
const NOT_A_LIST: &[u8] = include_bytes!("../../tests/release-curl/notalist.json");
const PAGE: &str = "https://forge.example/example/grimoire/releases/tag/";

fn a_feed_offers_each_branch_its_newest() {
    // Preview takes the beta; Stable the release, never a beta. The draft (9.2.0) and the tag that is no
    // version ("nightly") are passed over, and a null body is no notes.
    let got = update_feed_read(NEWER);
    check!(got.is_some());
    let got = got.unwrap_or_default();
    let p = got.newest(true).cloned().unwrap_or_default();
    check!(p.version == "9.1.0-beta.1");
    check!(p.page == format!("{PAGE}v9.1.0-beta.1"));
    check!(p.notes == "The Ink pen, a pen that follows your pressure. Every text in Spanish");
    let st = got.newest(false).cloned().unwrap_or_default();
    check!(st.version == "9.0.0" && st.page == format!("{PAGE}v9.0.0"));
    check!(st.notes == "The first release of Grimoire 9: Grimoire, the handwritten-notebook app, with pages that turn *twice* as fast.");
    // Older than this version on both branches: each still names its newest (the page then says up to date).
    let got = update_feed_read(OLD).unwrap_or_default();
    check!(got.newest(true).map(|r| r.version.as_str()) == Some("2.3.0-beta.2"));
    check!(got.newest(false).map(|r| r.version.as_str()) == Some("2.2.0"));
    check!(update_version_cmp("2.2.0", "2.3.0") < 0 && update_version_cmp("2.3.0-beta.2", "2.3.0") < 0);
    // An error object, a page of HTML, a cut answer: no answer at all. An empty list: nothing offered.
    check!(update_feed_read(NOT_A_LIST).is_none());
    check!(update_feed_read(b"<html><body>Rate limited</body></html>").is_none());
    check!(update_feed_read(&NEWER[..NEWER.len() / 2]).is_none());
    check!(update_feed_read(b"").is_none());
    check!(update_feed_read(b"[]") == Some(FeedAnswer::default()));
}

fn a_feed_picks_by_version_and_flag() {
    let one = |tag: &str, pre: bool, page: &str| {
        format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":{pre},"html_url":"{page}","body":"Notes of {tag}."}}"#)
    };
    // Out of order, a tag without its "v", a release whose flag says prerelease, an RC: by version.
    let list = format!(
        "[{},{},{},{},{}]",
        one("v9.0.1", false, "https://f.example/a"),
        one("9.0.3", false, "https://f.example/b"),
        one("v9.0.4", true, "https://f.example/c"),
        one("v9.0.5-rc.2", false, "https://f.example/d"),
        one("v9.0.2", false, "https://f.example/e")
    );
    let got = update_feed_read(list.as_bytes()).unwrap_or_default();
    check!(got.newest(true).map(|r| r.version.as_str()) == Some("9.0.5-rc.2"));
    check!(got.newest(false).map(|r| (r.version.as_str(), r.page.as_str())) == Some(("9.0.3", "https://f.example/b")));
    // A page a card cannot show (not https, a space in it, longer than RELEASE_PAGE_MAX) takes its release out.
    let long = format!("https://f.example/{}", "x".repeat(RELEASE_PAGE_MAX));
    let list = format!(
        "[{},{},{},{}]",
        one("v9.1.0", false, "http://f.example/plain"),
        one("v9.0.9", false, "https://f.example/a b"),
        one("v9.0.8", false, &long),
        one("v9.0.7", false, "https://f.example/ok")
    );
    let got = update_feed_read(list.as_bytes()).unwrap_or_default();
    check!(got.newest(false).map(|r| r.version.as_str()) == Some("9.0.7"));
    // Tags no version: "v9", "9.0", "v9.0.0-alpha.1", "vv9.0.0".
    let list = format!("[{},{},{},{}]", one("v9", false, "https://f.example/a"), one("9.0", false, "https://f.example/b"),
        one("v9.0.0-alpha.1", true, "https://f.example/c"), one("vv9.0.0", false, "https://f.example/d"));
    check!(update_feed_read(list.as_bytes()) == Some(FeedAnswer::default()));
    // Items that are no objects, and a release with no tag, are passed over; the rest are read.
    let list = format!(r#"[1,"x",null,{{"html_url":"https://f.example/n"}},{}]"#, one("v9.0.0", false, "https://f.example/a"));
    check!(update_feed_read(list.as_bytes()).unwrap_or_default().newest(false).map(|r| r.version.as_str()) == Some("9.0.0"));
}

fn the_notes_first_lines() {
    check!(update_notes_lines("") == "");
    check!(update_notes_lines("## Only a heading\n\n---\n") == "");
    check!(update_notes_lines("First line\nsecond line.\n\nNot this.") == "First line second line.");
    check!(update_notes_lines("# Title\n\n> A quote, **bold** and _plain_words_.\n") == "A quote, bold and _plain_words_.");
    check!(update_notes_lines("- one\n- two!\n3. three\n\nfour") == "one. two! three");
    check!(update_notes_lines("[text](https://e.example/a) and ![shot](s.png)[b](c) <br/>end [not a link]") == "text and b end [not a link]");
    check!(update_notes_lines("```\ncode\n```\nAfter the fence") == "After the fence");
    check!(update_notes_lines("<!-- a comment -->\nText ~~gone~~ stays\tand\u{7}tabs") == "Text gone stays and tabs");
    // Cut on a character's boundary, with "..." at the cut, never past RELEASE_NOTES_MAX bytes.
    let long = "ñ".repeat(RELEASE_NOTES_MAX);
    let cut = update_notes_lines(&long);
    check!(cut.len() <= RELEASE_NOTES_MAX && cut.ends_with("...") && cut.starts_with("ññ"));
    let words = "word ".repeat(200);
    let cut = update_notes_lines(&words);
    check!(cut.len() <= RELEASE_NOTES_MAX && cut.ends_with(" word..."));
}

fn the_answer_is_kept_for_a_day() {
    const FEED: &str = "https://releases.example/list";
    let got = update_feed_read(NEWER).unwrap_or_default();
    let text = update_feed_cache_text(FEED, 1_700_000_000, &got);
    check!(update_feed_cache_read(&text, FEED, 1_700_000_000) == Some((got.clone(), 1_700_000_000)));
    check!(update_feed_cache_read(&text, FEED, 1_700_000_000 + FEED_FRESH_SECS - 1).is_some());
    // A day old, from before the clock was set back, another feed's: asked again.
    check!(update_feed_cache_read(&text, FEED, 1_700_000_000 + FEED_FRESH_SECS).is_none());
    check!(update_feed_cache_read(&text, FEED, 1_699_999_999).is_none());
    check!(update_feed_cache_read(&text, "https://releases.example/other", 1_700_000_000).is_none());
    // A branch the feed offers nothing on stays empty; a broken line or a text that is not the cache's is none.
    let half = FeedAnswer { preview: got.preview.clone(), stable: None };
    let text = update_feed_cache_text(FEED, 5, &half);
    check!(update_feed_cache_read(&text, FEED, 6) == Some((half, 5)));
    check!(update_feed_cache_read(&format!("{text}stable=nine https://f.example/a\n"), FEED, 6).is_none());
    check!(update_feed_cache_read(&format!("{text}preview=9.0.0 http://f.example/a\n"), FEED, 6).is_none());
    check!(update_feed_cache_read("feed=https://releases.example/list\n", FEED, 6).is_none());
    check!(update_feed_cache_read("", FEED, 6).is_none());
}

#[test]
fn test_update() {
    run!(versions_order_as_kpm_orders_them);
    run!(the_newest_grimoire_in_kpms_search);
    run!(the_request_is_written_for_the_launcher);
    run!(a_feed_offers_each_branch_its_newest);
    run!(a_feed_picks_by_version_and_flag);
    run!(the_notes_first_lines);
    run!(the_answer_is_kept_for_a_day);
    done();
}
