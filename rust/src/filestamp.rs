//! filestamp: the number a cache tells a changed file by (Rust only, 2.5, issue #660). backlinks.ini,
//! graph-index.ini, roam-index.ini, ink-ledger.ini and the page texts in .ink-index/ each keep what a file said
//! beside the stamp it had when it was read, and read it again when its stamp is another.
//!
//! **A stamp outlives a restart.** It is a hash of the file's size and of the times it was last written and last
//! changed, with their nanoseconds: what the storage keeps. It has neither the device's number nor the inode's, which
//! it had until 2.5: the Kindle's /mnt/us is a FUSE file system that hands out inode numbers of its own as files are
//! looked at, and a device is numbered as it is mounted, so every cache could be built again after each restart.
//! The change time tells a file put back with its old time (a copy that keeps times). The Kindle's storage keeps it;
//! one that keeps none says the same of a file each time, and adds nothing.
//!
//! **What the inode was there for** is a file written twice at one size within a step of the storage's clock (10 ms
//! on the Kindle, 1 s on some storages, 2 s on FAT): a small links.ini, say. Its times can then be the same, and no
//! stamp tells the two apart. So a stamp says whether that could still happen as it was made: a file last written or
//! last changed within STAMP_NEAR_S of the clock is not settled, its stamp is even, and such a stamp holds for nothing,
//! itself included. (Both times are asked: a file put in place with an old time of its own is new by its change time
//! alone.) The file is read once more at the next check, when it is settled (its stamp odd), and then not again until
//! it changes. No file is opened for a stamp: it is one stat.
//!
//! A clock set back changes nothing of this: a file written after it gets another time than it had, and one whose
//! times are ahead of the clock by more than STAMP_NEAR_S is settled, as nothing written now could share them.
//!
//! What is left. Not told apart: a file written again at the same size where the clock was set back to the very step it
//! was first written in; and, where the storage keeps no change time of its own (FAT, ExFAT), a file replaced by
//! another of the same size that was given the same time. Read once more without need: a file on FAT written since it
//! was mounted, as FAT may say its times finer until it is mounted again than after.

use std::os::unix::fs::MetadataExt;

/// How near the clock one of a file's times must be for another write to share it: the longest step of a storage's clock
/// (FAT's).
pub const STAMP_NEAR_S: i64 = 2;

/// What a stamp is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    size: u64,
    /// last written, and last changed: seconds and nanoseconds
    mtime: (i64, i64),
    ctime: (i64, i64),
}

fn nanos(t: (i64, i64)) -> i128 {
    t.0 as i128 * 1_000_000_000 + t.1 as i128
}

// The stamp of f with the clock at `now` (nanoseconds since 1970): never 0, odd when it is settled.
fn stamp_of(f: &Seen, now: i128) -> u64 {
    let v = [f.size, f.mtime.0 as u64, f.mtime.1 as u64, f.ctime.0 as u64, f.ctime.1 as u64];
    let mut h: u64 = 1469598103934665603; // FNV-1a
    for x in v {
        for b in (0..64).step_by(8) {
            h = (h ^ ((x >> b) & 0xFF)).wrapping_mul(1099511628211);
        }
    }
    let settled = [f.mtime, f.ctime].iter().all(|&t| (now - nanos(t)).abs() > STAMP_NEAR_S as i128 * 1_000_000_000);
    // (the last bit but one is set, so the stamp of a file that is there is never 0)
    (h | 3) - !settled as u64
}

/// The stamp of the file `md` is of, as it was when it was asked. A file is looked at before it is read: one written
/// meanwhile has another stamp at the next check.
pub fn file_stamp_of(md: &std::fs::Metadata) -> u64 {
    let f = Seen { size: md.size(), mtime: (md.mtime(), md.mtime_nsec()), ctime: (md.ctime(), md.ctime_nsec()) };
    #[cfg(test)]
    let f = tests_clock::steps(f);
    stamp_of(&f, now_nanos())
}

/// The stamp of what is at `path` now (a link is not followed), 0 when nothing is.
pub fn file_stamp(path: &str) -> u64 {
    std::fs::symlink_metadata(path).map_or(0, |md| file_stamp_of(&md))
}

/// Whether what was read of a file at stamp `kept` is still what it says at stamp `now`. Two stamps of no file (0)
/// hold; a stamp made before its file had settled holds for nothing.
pub fn stamp_holds(kept: u64, now: u64) -> bool {
    kept == now && (kept == 0 || stamp_settled(kept))
}

/// Whether no later write could leave the file with this stamp.
pub fn stamp_settled(stamp: u64) -> bool {
    stamp & 1 == 1
}

/// `now` is `kept`'s file with nothing new to say but that it has settled: a cache whose file was read again and said
/// the same need not be written for it.
pub fn stamp_only_settled(kept: u64, now: u64) -> bool {
    kept != 0 && kept | 1 == now
}

thread_local! {
    static LATER_S: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}
/// Tests only: this thread's stamps are made as if the clock were s seconds later than it is, so that no test waits for
/// the files it has just written to settle (a file's change time cannot be set).
#[doc(hidden)]
pub fn filestamp_later_for_tests(s: i64) {
    LATER_S.with(|c| c.set(s));
}
fn now_nanos() -> i128 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i128);
    t + LATER_S.with(|c| c.get()) as i128 * 1_000_000_000
}

/// What the unit tests set of the clock, on their own thread and until the value is dropped: that it is some seconds
/// later than it is, so that no test waits for a file to settle, and that the storage's times move in steps of so
/// many seconds, as FAT's do.
#[cfg(test)]
pub(crate) mod tests_clock {
    use super::{filestamp_later_for_tests as set_later, Seen};
    use std::cell::Cell;

    thread_local! {
        static STEP_S: Cell<i64> = const { Cell::new(0) };
    }
    pub(crate) struct Clock;
    impl Clock {
        pub(crate) fn later(s: i64) -> Clock {
            set_later(s);
            Clock
        }
        /// Every file's times in steps of s seconds: files written one after another in a step have the same times.
        pub(crate) fn in_steps(s: i64) -> Clock {
            STEP_S.with(|c| c.set(s));
            Clock
        }
        /// What a same-second test writes at one size, one after another: the times to give the files, their own (None)
        /// or one of a month ago, as a file put back from a copy has.
        pub(crate) fn times() -> [Option<std::time::SystemTime>; 2] {
            [None, Some(std::time::SystemTime::now() - std::time::Duration::from_secs(30 * 86_400))]
        }
        pub(crate) fn set_later(&self, s: i64) {
            set_later(s);
        }
    }
    impl Drop for Clock {
        fn drop(&mut self) {
            set_later(0);
            STEP_S.with(|c| c.set(0));
        }
    }
    pub(super) fn steps(f: Seen) -> Seen {
        match STEP_S.with(|c| c.get()) {
            0 => f,
            s => Seen { size: f.size, mtime: (f.mtime.0 / s * s, 0), ctime: (f.ctime.0 / s * s, 0) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i128 = 1_000_000_000;

    fn dir(tag: &str) -> std::path::PathBuf {
        let base = std::env::var("GRIMOIRE_TEST_TMP").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let r = base.join(format!("grimoire-filestamp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(&r).unwrap();
        r
    }
    fn seen(p: &std::path::Path) -> Seen {
        let m = std::fs::symlink_metadata(p).unwrap();
        Seen { size: m.size(), mtime: (m.mtime(), m.mtime_nsec()), ctime: (m.ctime(), m.ctime_nsec()) }
    }

    // A restart, a remount: the same file with another inode on another device. What a stamp is made of is the same,
    // and so is the stamp.
    #[test]
    fn a_stamp_knows_nothing_of_the_inode_or_the_device() {
        let d = dir("remount");
        let (a, b) = (d.join("a"), d.join("b"));
        std::fs::write(&a, "link.1=00000001,p2\n").unwrap();
        std::fs::copy(&a, &b).unwrap();
        let when = std::time::SystemTime::now() - std::time::Duration::from_millis(3_600_123);
        for p in [&a, &b] {
            std::fs::File::options().write(true).open(p).unwrap().set_modified(when).unwrap();
        }
        assert_ne!(std::fs::metadata(&a).unwrap().ino(), std::fs::metadata(&b).unwrap().ino());
        // (no program sets a change time: b's is said to be a's, as it is for one file mounted twice)
        let (a, b) = (seen(&a), Seen { ctime: seen(&a).ctime, ..seen(&b) });
        assert_eq!(a, b);
        let now = now_nanos() + 3600 * S;
        assert_eq!(stamp_of(&a, now), stamp_of(&b, now));
        assert!(stamp_holds(stamp_of(&a, now), stamp_of(&b, now + 40 * 86_400 * S)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn each_thing_the_storage_keeps_of_a_file_is_in_its_stamp() {
        let f = Seen { size: 40, mtime: (1_700_000_000, 120_000_000), ctime: (1_700_000_000, 130_000_000) };
        let now = nanos(f.mtime) + 3600 * S;
        let kept = stamp_of(&f, now);
        assert!(stamp_settled(kept) && stamp_holds(kept, kept));
        for other in [
            Seen { size: 41, ..f },
            Seen { mtime: (f.mtime.0 + 1, f.mtime.1), ..f },
            Seen { mtime: (f.mtime.0 - 1, f.mtime.1), ..f }, // (written with the clock set back)
            Seen { mtime: (f.mtime.0, f.mtime.1 + 10_000_000), ..f },
            Seen { ctime: (f.ctime.0 + 1, f.ctime.1), ..f }, // (put back with its old time)
            Seen { ctime: (f.ctime.0, f.ctime.1 + 10_000_000), ..f },
        ] {
            let s = stamp_of(&other, now);
            assert!(!stamp_holds(kept, s) && !stamp_only_settled(kept, s), "{other:?}");
        }
    }

    // While another write could still leave the file as it is (the same step of the storage's clock, the same size), a
    // stamp holds for nothing; once none could, it holds from then on.
    #[test]
    fn a_stamp_made_too_soon_holds_for_nothing() {
        for (mtime, name) in [((1_700_000_000, 120_000_000), "nanoseconds"), ((1_700_000_000, 0), "whole seconds")] {
            let f = Seen { size: 40, mtime, ctime: mtime };
            let at = |after: i128| stamp_of(&f, nanos(mtime) + after);
            for soon in [0, 1, S, 2 * S] {
                let kept = at(soon);
                assert!(kept != 0 && !stamp_settled(kept), "{name}, {soon} ns after");
                for later in [soon, 2 * S, 2 * S + 1, 3600 * S] {
                    assert!(!stamp_holds(kept, at(later)), "{name}, {soon} ns after, looked at {later} ns after");
                }
                assert!(stamp_only_settled(kept, at(3 * S)));
            }
            let kept = at(2 * S + 1);
            assert!(stamp_settled(kept) && stamp_holds(kept, at(3600 * S)));
            assert!(!stamp_holds(0, kept) && !stamp_holds(kept, 0) && !stamp_only_settled(0, kept) && stamp_holds(0, 0));
        }
    }

    // A file put in place with an old time of its own (a restored one), or one ahead of the clock, is as new as its
    // change time: another put there in the same step, at that size and with that time, would leave the same stamp.
    #[test]
    fn a_file_put_in_place_with_a_time_of_its_own_settles_by_its_change_time() {
        let placed = (1_700_000_000, 0);
        for own in [placed.0 - 30 * 86_400, placed.0 + 86_400] {
            let f = Seen { size: 40, mtime: (own, 0), ctime: placed };
            let at = |after: i128| stamp_of(&f, nanos(placed) + after);
            for soon in [0, S / 1000, 2 * S] {
                assert!(!stamp_settled(at(soon)) && !stamp_holds(at(soon), at(soon)), "{own}, {soon} ns after");
            }
            assert!(stamp_only_settled(at(0), at(3 * S)) && stamp_holds(at(2 * S + 1), at(3600 * S)));
        }
    }

    // A file from before the clock was set back is ahead of it. Nothing written now can share its time, so it is not
    // read again at every check until the clock has caught up, which may take years.
    #[test]
    fn a_file_ahead_of_a_clock_set_back_is_settled() {
        let f = Seen { size: 40, mtime: (1_700_000_000, 120_000_000), ctime: (1_700_000_000, 120_000_000) };
        let at = |after: i128| stamp_of(&f, nanos(f.mtime) + after);
        let kept = at(-3600 * S);
        assert!(stamp_settled(kept) && stamp_holds(kept, at(-3599 * S)) && stamp_holds(kept, at(3600 * S)));
        // (near its time again, nothing is trusted for as long as a write could share it)
        assert!(!stamp_settled(at(-2 * S)) && !stamp_holds(kept, at(-S)) && !stamp_holds(kept, at(S)));
    }

    #[test]
    fn a_file_on_the_storage_is_told_by_its_stamp() {
        let d = dir("files");
        let p = d.join("links.ini");
        let path = p.to_str().unwrap();
        assert_eq!(file_stamp(path), 0);
        std::fs::write(&p, "one").unwrap();
        let soon = file_stamp(path);
        assert!(soon != 0 && !stamp_settled(soon));
        let clock = tests_clock::Clock::later(5);
        let kept = file_stamp(path);
        assert!(stamp_settled(kept) && stamp_only_settled(soon, kept) && !stamp_holds(soon, kept) && stamp_holds(kept, file_stamp(path)));
        // Written again at the same size, its time set back to what it was: the change time tells.
        let was = std::fs::metadata(&p).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20)); // (some systems' file times move in steps)
        std::fs::write(&p, "two").unwrap();
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(was).unwrap();
        assert!(!stamp_holds(kept, file_stamp(path)));
        // A link is itself, never what it points at.
        let link = d.join("link");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        assert_ne!(file_stamp(link.to_str().unwrap()), file_stamp(path));
        drop(clock);
        let _ = std::fs::remove_dir_all(&d);
    }
}
