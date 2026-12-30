//! A Kindle opens /var/local by itself at each start of its framework (userfonts.rs, `closed_again`). What Grimoire keeps in its own folder is
//! there after that as it was: a computer is paired by one start of Grimoire (this very program, started again), the folder is opened by the
//! commands that a Kindle has in /etc/upstart/framework.conf, and another start looks. (The fonts: tests/test_sec_font_verdict.rs.)

use crate::link;
use crate::userfonts::{own_file_read, Unread, OPENS_AGAIN};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const DO: &str = "OWN_FOLDER_DO";
const AT: &str = "OWN_FOLDER_AT";

/// A home of the test's own: `state` is Grimoire's own folder there, beside `notebooks`.
struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Home {
        let base = std::env::var("GRIMOIRE_TEST_TMP").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
        let at = base.join(format!("own-folder-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(at.join("notebooks/fonts")).unwrap();
        std::fs::create_dir(at.join("var")).unwrap();
        Home(at)
    }
    fn state(&self) -> PathBuf {
        self.0.join("var/grimoire")
    }
    /// One start of Grimoire that does this, a word after the other, and ends: what each `look` saw, and the log.
    fn grimoire(&self, does: &str) -> (Vec<String>, String) {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "ownfolder_tests::one_start", "--ignored", "--nocapture"]);
        let out = c.env(DO, does).env(AT, &self.0).env("GRIMOIRE_STATE", self.state()).output().unwrap();
        let (is, log) = (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned());
        assert!(out.status.success(), "{does}: {is}{log}");
        (is.lines().filter_map(|l| Some(l.split_once("IS ")?.1.to_string())).collect(), log)
    }
    fn sees(&self) -> String {
        self.grimoire("look").0.remove(0)
    }
    /// Everything in Grimoire's own folder, the folder itself first, by its mode.
    fn all(&self) -> Vec<(String, u32)> {
        fn walk(at: &Path, of: &Path, v: &mut Vec<(String, u32)>) {
            v.push((at.strip_prefix(of).unwrap().to_string_lossy().into_owned(), std::fs::symlink_metadata(at).unwrap().mode() & 0o7777));
            if at.is_dir() {
                std::fs::read_dir(at).unwrap().for_each(|e| walk(&e.unwrap().path(), of, v));
            }
        }
        let mut v = Vec::new();
        walk(&self.state(), &self.0.join("var"), &mut v);
        v.sort();
        v
    }
    /// Only its owner may do anything there; and what is there.
    fn closed(&self) -> Vec<String> {
        let all = self.all();
        assert!(all.iter().all(|(n, mode)| mode & 0o077 == 0 && !n.contains("aside")), "{all:?}");
        all.into_iter().map(|a| a.0).collect()
    }
    fn beside(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.0.join("var")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(self.state(), std::fs::Permissions::from_mode(0o700));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a Kindle does to all of /var/local each time its framework starts, line by line (/etc/upstart/framework.conf; there the group is `javausers`,
/// here it is another one of this user's, where there is one).
fn kindle_starts(dir: &Path) {
    let groups = String::from_utf8(Command::new("id").arg("-G").output().unwrap().stdout).unwrap();
    // SAFETY: getegid takes no arguments.
    let own = unsafe { libc::getegid() }.to_string();
    let group = groups.split_whitespace().find(|g| *g != own).unwrap_or(&own).to_string();
    let does = r#"chgrp -R "$group" "$dir" && chmod -R g=u "$dir" && find "$dir" -type d -exec chmod g+s '{}' \;"#;
    assert!(Command::new("sh").args(["-c", does]).env("group", &group).env("dir", dir).status().unwrap().success());
    let m = std::fs::metadata(dir).unwrap();
    assert_eq!((m.mode() & 0o7777, m.gid().to_string()), (0o2770, group), "as on the Kindle");
}
/// What docs/KINDLE.md tells a person to do about a folder or files that others may open.
fn as_the_guide_says(dir: &Path) {
    assert!(Command::new("chmod").args(["-R", "go="]).arg(dir).status().unwrap().success());
}
fn chmod(at: &Path, mode: u32) {
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
}

// ---- one start ----

/// A computer is paired, as its own program and the card on this side do it.
fn pairs(name: &str, now: u32) -> bool {
    let mut c = link::computer::Computer::new(name);
    link::link_set_enabled(true);
    if link::pair_card_open(now).is_err() {
        return false;
    }
    let a = link::plain_route("/link/v2/pair/begin", c.begin().as_bytes(), now).unwrap();
    let m = c.reveal(&a).unwrap();
    link::plain_route("/link/v2/pair/reveal", m.as_bytes(), now).unwrap();
    link::plain_route("/link/v2/pair/confirm", c.confirm(true).as_bytes(), now + 10).unwrap();
    let good = link::pair_confirm(now + 1500);
    link::pair_card_close();
    good
}
/// The computers this start of Grimoire knows.
fn seen() -> String {
    link::peers().into_iter().map(|p| p.name).collect::<Vec<_>>().join(", ")
}

#[test]
#[ignore = "the other tests run it, as a program of its own"]
fn one_start() {
    let (Ok(does), Some(at)) = (std::env::var(DO), std::env::var_os(AT).map(PathBuf::from)) else { return };
    let state = PathBuf::from(std::env::var_os("GRIMOIRE_STATE").unwrap());
    assert_eq!(crate::store::store_init(at.join("notebooks").to_str().unwrap()), 0);
    for word in does.split(' ') {
        match word {
            "look" => println!("\nIS {}", seen()),
            "pair" => assert!(pairs("Laptop 1", 10_000), "it is kept"),
            "more" => assert!(pairs("Laptop 2", 20_000), "it is kept"),
            "no" => assert!(!pairs("Laptop 1", 10_000), "nothing can be kept"),
            "kindle" => kindle_starts(&state),
            "chmod" => as_the_guide_says(&state),
            // (the first check of the fonts in a run, which alone may make the folder afresh)
            "fonts" => println!("\nIS fonts {}", crate::userfonts::bg_font_check(crate::userfonts::USERFONTS_AFRESH, 300.0)),
            // what stood at the folder's name is gone, and the folder is there again
            "back" => {
                std::fs::remove_file(&state).unwrap();
                std::fs::rename(at.join("var/away"), &state).unwrap();
            }
            "rest" => std::thread::sleep(std::time::Duration::from_millis(3200)),
            _ => panic!("{word}"),
        }
    }
}

// ---- the tests ----

const SAID: &str = "were open to a group of this system's (a Kindle's start does that): closed again";
const NOT_USED: &str = "cannot be used (";
/// The one line that says why something there is not used.
fn says_why(log: &str, line: &str) {
    assert!(log.matches(NOT_USED).count() == 1 && log.contains(line), "{line}: {log}");
}
fn me() -> u32 {
    // SAFETY: geteuid takes no arguments.
    unsafe { libc::geteuid() }
}

/// The Kindle was started again, and then Grimoire: the paired computers are there, and only their owner may read the file; the log says once what was
/// done, and names nothing.
#[test]
fn a_kindles_start_costs_nothing() {
    let h = Home::new("start");
    let (was, log) = h.grimoire("pair look");
    let there = h.closed();
    assert!(was == ["Laptop 1"] && there.len() == 4 && !log.contains(SAID) && !log.contains(NOT_USED), "{was:?} {there:?} {log}");
    for _ in 0..2 {
        kindle_starts(&h.state());
        assert!(h.all().iter().all(|(_, mode)| [0o2770, 0o660].contains(mode)), "{:?}", h.all());
        let (is, log) = h.grimoire("look");
        assert_eq!(is, ["Laptop 1"]);
        assert_eq!((h.closed(), h.beside()), (there.clone(), vec!["grimoire".to_string()]));
        assert_eq!(log.matches(SAID).count(), 1, "{log}");
        assert!(log.contains(&format!("own folder: {} folder(s) and file(s) of it", there.len())) && !log.contains(h.0.to_str().unwrap()), "{log}");
        assert!(!h.grimoire("look").1.contains(SAID));
    }
    kindle_starts(&h.state());
    h.grimoire("more");
    assert_eq!(h.sees(), "Laptop 1, Laptop 2");
    h.closed();
}

/// Only the framework starts again, while Grimoire runs, between two things it writes: both are there, in this run and in the next one.
#[test]
fn the_framework_starts_again_while_grimoire_runs() {
    let h = Home::new("run");
    let (is, log) = h.grimoire("pair kindle more look kindle look");
    assert_eq!(is, ["Laptop 1, Laptop 2", "Laptop 1, Laptop 2"]);
    assert_eq!(log.matches(SAID).count(), 1, "once a run: {log}");
    assert_eq!(h.sees(), is[0]);
    // (opened after the last thing that run wrote, and closed by the look just now)
    h.closed();
}

/// The first check of the fonts in a run moved the folder aside, with all that was in it: it does so no more, whatever the folder's bits are.
#[test]
fn the_folder_with_everything_in_it_is_never_moved_aside() {
    let h = Home::new("fonts");
    h.grimoire("pair");
    kindle_starts(&h.state());
    let (is, log) = h.grimoire("fonts look");
    assert_eq!(is, ["fonts 0", "Laptop 1"]);
    assert!(h.beside() == ["grimoire"] && !log.contains("moved aside"), "{log}");
    h.closed();
    // one that everybody can write is not used, and stays where it is, as it is
    for mode in [0o702, 0o777, 0o2772] {
        chmod(&h.state(), mode);
        let (is, log) = h.grimoire("fonts no look");
        assert_eq!(is, ["fonts 6", ""]);
        assert!(log.contains(&format!("fonts: Grimoire's own folder can be written by others (mode {mode:04o}) and is not closed again")), "{log}");
        says_why(&log, &format!("own folder: the folder itself cannot be used (it is not Grimoire's own: a folder, owner {}, mode {mode:04o}): nothing is read from it or written over it", me()));
        assert_eq!((h.beside(), h.all()[0].1), (vec!["grimoire".to_string()], mode));
    }
    chmod(&h.state(), 0o700);
    assert_eq!(h.sees(), "Laptop 1");
}

/// Somebody opened all of it to everybody, or copied it back so: nothing is used or written over, the log says why, and with the one command of
/// docs/KINDLE.md the paired computers are there, in the same run. With the topmost folder alone closed they are not, and the log says that too.
#[test]
fn a_folder_opened_to_everybody_is_there_again_with_one_command() {
    let h = Home::new("everybody");
    h.grimoire("pair");
    let there = h.closed();
    for (bits, line) in [
        ("755", format!("own folder: a file in it cannot be used (others may open it: a file, owner {}, mode 0755)", me())),
        ("777", format!("own folder: the folder itself cannot be used (it is not Grimoire's own: a folder, owner {}, mode 0777)", me())),
        ("777", format!("own folder: the folder of 16 digits in it cannot be used (it is not Grimoire's own: a folder, owner {}, mode 0777)", me())),
    ] {
        assert!(Command::new("chmod").args(["-R", bits]).arg(h.state()).status().unwrap().success());
        if line.contains("16 digits") {
            chmod(&h.state(), 0o700);
        }
        let (is, log) = h.grimoire("no look chmod rest look");
        assert_eq!(is, ["", "Laptop 1"], "{bits}");
        says_why(&log, &line);
        assert_eq!((h.closed(), h.sees()), (there.clone(), "Laptop 1".to_string()), "{bits}");
    }
}

/// The peers file by itself does not open for one start, or others may open it: nothing is written over it, and at the next start it is read.
#[test]
fn a_file_that_is_not_to_be_had_for_one_start_is_there_at_the_next() {
    let h = Home::new("one");
    h.grimoire("pair");
    let file = std::fs::read_dir(h.state()).unwrap().next().unwrap().unwrap().path().join("link/peers");
    let was = std::fs::read(&file).unwrap();
    // (root opens a file whatever its bits are)
    for bits in [0o644, 0o000].into_iter().filter(|&b| b != 0 || me() != 0) {
        chmod(&file, bits);
        let (is, log) = h.grimoire("no look");
        assert_eq!((is, std::fs::metadata(&file).unwrap().mode() & 0o7777), (vec![String::new()], bits));
        says_why(&log, &format!("own folder: a file in it cannot be used ({}", if bits == 0 { "it does not open, " } else { "others may open it: a file, " }));
        chmod(&file, 0o600);
        assert!(std::fs::read(&file).unwrap() == was && h.sees() == "Laptop 1", "{bits:o}");
        h.closed();
    }
}

/// What stood at the folder's name was not Grimoire's own at the first look and is gone a moment later: the paired computers are there then, in the
/// same run; and where the first check of the fonts made the folder afresh, a computer can be paired in the same run.
#[test]
fn a_store_that_was_shut_out_looks_again() {
    let h = Home::new("again");
    h.grimoire("pair");
    std::fs::rename(h.state(), h.0.join("var/away")).unwrap();
    std::os::unix::fs::symlink(h.0.join("var/away"), h.state()).unwrap();
    let (is, _) = h.grimoire("no look back rest look more look");
    assert_eq!(is, ["", "Laptop 1", "Laptop 1, Laptop 2"]);
    assert_eq!(h.sees(), is[2]);

    let h = Home::new("afresh");
    std::fs::write(h.state(), b"a file where the folder was").unwrap();
    let (is, log) = h.grimoire("no fonts rest pair look");
    assert!(is == ["fonts 0", "Laptop 1"] && log.contains("(a file, owner "), "{is:?} {log}");
    assert_eq!(h.beside().len(), 2);
    assert_eq!(h.sees(), "Laptop 1");
}

/// A file there that only a group can read or write is closed again and read. One that everybody can, one with a second name, and a link are not, and
/// their bits stay as they are.
#[test]
fn only_what_a_group_alone_can_open_is_closed_again() {
    let h = Home::new("file");
    std::fs::create_dir(h.state()).unwrap();
    let dir: std::os::fd::OwnedFd = std::fs::File::open(h.state()).unwrap().into();
    let (one, two) = (h.state().join("one"), h.state().join("two"));
    std::fs::write(&one, b"keys").unwrap();
    let is = || std::fs::symlink_metadata(&one).unwrap().mode() & 0o7777;
    for mode in [0o600, 0o640, 0o620, 0o660, 0o670] {
        chmod(&one, mode);
        assert_eq!((own_file_read(&dir, "one", 99), is()), (Ok(Some(b"keys".to_vec())), 0o600), "{mode:o}");
    }
    for mode in [0o604, 0o602, 0o601, 0o644, 0o664, 0o666] {
        chmod(&one, mode);
        assert_eq!((own_file_read(&dir, "one", 99), is()), (Err(Unread::Shut), mode), "{mode:o}");
    }
    // (the system's own pass opens it again right after a change: it is closed three times, and looked at after the last one too)
    for (times, read, mode) in [(1, Ok(Some(b"keys".to_vec())), 0o600), (2, Ok(Some(b"keys".to_vec())), 0o600), (3, Err(Unread::Shut), 0o660)] {
        chmod(&one, 0o660);
        OPENS_AGAIN.set(times);
        assert_eq!((own_file_read(&dir, "one", 99), is(), OPENS_AGAIN.get()), (read, mode, 0), "{times}");
    }
    chmod(&one, 0o660);
    std::fs::hard_link(&one, &two).unwrap();
    assert_eq!((own_file_read(&dir, "one", 99), is()), (Err(Unread::Shut), 0o660));
    chmod(&one, 0o600);
    assert!(own_file_read(&dir, "one", 99).is_ok(), "as before");
    // what is no file of Grimoire's, whatever its bits are
    assert_eq!(own_file_read(&dir, "one", 3), Err(Unread::Bad), "too long");
    std::fs::remove_file(&two).unwrap();
    std::os::unix::fs::symlink(&one, &two).unwrap();
    assert_eq!(own_file_read(&dir, "two", 99), Err(Unread::Bad));
}
