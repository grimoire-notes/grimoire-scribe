//! Live view over the USB cable (issue #644): nonblocking access to the launcher's helper (kindle/app/usbnet.sh),
//! which makes the Kindle a network adapter for the computer on its USB port. Up while Live view is on and the
//! setting is (usbnet_sync, every tick), down as soon as either is not. The helper runs as a child of its own, one
//! run at a time, with a limit on each, so the UI thread never waits for it; what has to be undone at the end is the
//! helper's work and the launcher's (stop-owned), never this process's. The adapter's two hardware addresses are made
//! at random once and kept in Grimoire's own folder; neither they nor any address is logged.
use crate::qlog;
use crate::util::FixedStr;
use std::cell::RefCell;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Why the USB port is not Live view's: the helper's reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsbWhy {
    /// something else has the port, or the Kindle's own USB service runs
    Busy,
    /// another USB network is on already: its address is used as it is
    OtherNetwork,
    /// the kernel has not the parts
    Unsupported,
    /// anything else (grimoire.log says what)
    Failed,
}
/// The cable, as the Live view card shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UsbNet {
    /// the setting is off, or Live view is
    #[default]
    Off,
    /// waiting for a computer: starting, or no computer is on the cable
    Waiting,
    /// a computer is on the cable and has no address yet
    Connecting,
    /// a computer is on the cable and has its address: Grimoire's own on it
    Connected(FixedStr<16>),
    Refused(UsbWhy),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    Up,
    Down,
    Status,
}
/// What the helper last left: the port as it was, the adapter on it, or a refusal, which stands until Live view or
/// the setting has been off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Side {
    #[default]
    Off,
    Up,
    Refused(UsbWhy),
}
struct Job {
    child: Child,
    start: Instant,
    output: Vec<u8>,
    failed: bool,
    verb: Verb,
}
#[derive(Default)]
struct State {
    script: String,
    /// the helper was there at init (this build has one: a Kindle)
    available: bool,
    macs: Option<String>,
    want: bool,
    port: i32,
    side: Side,
    /// a run that failed half-way is undone before anything else
    tidy: bool,
    job: Option<Job>,
    /// the card is up: what the cable does is asked every WATCH_EVERY
    watched: bool,
    asked: Option<Instant>,
    link: bool,
    address: Option<FixedStr<16>>,
}
thread_local! {static STATE:RefCell<State>=RefCell::new(State::default());}

const WATCH_EVERY: Duration = Duration::from_secs(2);
/// The most a report may hold.
const MAX_OUTPUT: usize = 1024;

fn limit(verb: Verb) -> Duration {
    // (the helper's own waits are shorter: these are for a tool of the Kindle's that never comes back)
    Duration::from_secs(match verb {
        Verb::Up => 25,
        Verb::Down => 15,
        Verb::Status => 5,
    })
}

pub fn usbnet_init(script: Option<&str>) {
    let script = script.unwrap_or("").to_string();
    let available = std::fs::metadata(&script).is_ok_and(|m| m.is_file());
    STATE.with(|s| *s.borrow_mut() = State { script, available, ..State::default() });
}
/// This build has the helper: the Live view card shows its switch.
pub fn usbnet_available() -> bool {
    STATE.with(|s| s.borrow().available)
}

/// Whether the cable is wanted now (Live view on, the setting on, the Kindle awake), and Grimoire's port. Called every
/// tick; a change acts at once.
pub fn usbnet_sync(want: bool, port: i32) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let want = want && s.available;
        if want != s.want {
            s.want = want;
            if !want {
                // An "up" under way is ended where it stands: "down" undoes any part of it.
                if s.job.as_ref().is_some_and(|j| j.verb == Verb::Up) {
                    end_job(&mut s);
                    s.side = Side::Up;
                }
                if s.side != Side::Up {
                    s.side = Side::Off;
                }
            }
        }
        s.port = port;
    });
    next();
}
/// The Live view card is up (or not): while it is, what the cable does is read every two seconds.
pub fn usbnet_watch(on: bool) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if on && !s.watched {
            s.asked = None; // (at once)
        }
        s.watched = on;
    });
}
pub fn usbnet_shown() -> UsbNet {
    STATE.with(|s| {
        let s = s.borrow();
        match s.side {
            _ if !s.want => UsbNet::Off,
            Side::Refused(why) => UsbNet::Refused(why),
            Side::Up if s.link => s.address.map_or(UsbNet::Connecting, UsbNet::Connected),
            _ => UsbNet::Waiting,
        }
    })
}
/// The interface `name` is the cable's own while Live view has it up: the card shows its address by its own line.
pub fn usbnet_owns(name: &str) -> bool {
    STATE.with(|s| s.borrow().side == Side::Up) && name.starts_with("usb")
}

/// Two locally administered addresses, the computer's side and the Kindle's, as the helper takes them: kept from the
/// first time on, so that the computer knows the adapter again.
fn macs() -> Option<String> {
    let kept = |t: &[u8]| std::str::from_utf8(t).ok().map(|t| t.trim_end().to_string()).filter(|t| macs_ok(t));
    let dir = match crate::userfonts::own_state_folder("usb", true) {
        Some(Ok(dir)) => Some(dir),
        Some(Err(why)) => {
            qlog!("usb: the adapter's addresses are for this run only (Grimoire's own folder: %s)", why);
            None
        }
        None => None,
    };
    if let Some(Ok(Some(t))) = dir.as_ref().map(|d| crate::userfonts::own_file_read(d, "mac", 64)) {
        if let Some(t) = kept(&t) {
            return Some(t);
        }
    }
    let mut b = [0u8; 12];
    if !crate::util::random_fill(&mut b) {
        return None;
    }
    let made = macs_from(&b);
    if let Some(d) = &dir {
        if !crate::userfonts::own_file_write(d, "mac", format!("{made}\n").as_bytes()) {
            qlog!("usb: the adapter's addresses could not be kept: they are for this run only");
        }
    }
    Some(made)
}
fn macs_from(b: &[u8; 12]) -> String {
    let mut b = *b;
    // Locally administered (bit 1) and one computer's (bit 0 clear), and the two never the same.
    b[0] = b[0] & 0xfc | 2;
    b[6] = b[6] & 0xfc | 2;
    if b[..6] == b[6..] {
        b[11] ^= 1;
    }
    let one = |m: &[u8]| m.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(":");
    format!("{} {}", one(&b[..6]), one(&b[6..]))
}
fn macs_ok(t: &str) -> bool {
    let ok = |m: &str| {
        m.len() == 17
            && m.bytes().enumerate().all(|(i, c)| if i % 3 == 2 { c == b':' } else { matches!(c, b'0'..=b'9' | b'a'..=b'f') })
            && matches!(m.as_bytes()[1], b'2' | b'6' | b'a' | b'e')
    };
    t.split_once(' ').is_some_and(|(a, b)| ok(a) && ok(b) && a != b)
}

fn end_job(s: &mut State) {
    if let Some(mut job) = s.job.take() {
        // SAFETY: this child was spawned in a new process group whose ID is its PID, and it is not reaped yet.
        unsafe {
            libc::kill(-(job.child.id() as i32), libc::SIGKILL);
        }
        let _ = job.child.wait();
    }
}

/// A run of the helper, in a process group of its own, with none of Grimoire's descriptors.
fn spawn(s: &State, verb: Verb, report: bool) -> Option<Child> {
    let mut command = Command::new("/bin/sh");
    command.arg(&s.script);
    match verb {
        Verb::Up => {
            command.args(["up", &s.port.to_string(), &std::process::id().to_string()]);
            command.env("GRIMOIRE_USB_MAC", s.macs.as_deref()?);
        }
        Verb::Down => {
            command.arg("down");
        }
        Verb::Status => {
            command.arg("status");
        }
    }
    command.stdin(Stdio::null()).stdout(if report { Stdio::piped() } else { Stdio::null() }).stderr(Stdio::null()).process_group(0);
    // SAFETY: after fork, only async-signal-safe fcntl calls touch this child's descriptor table (as the Wi-Fi
    // helper's: no app socket, framebuffer or input handle is inherited).
    unsafe {
        command.pre_exec(|| {
            for fd in 3..1024 {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                if flags >= 0 {
                    libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
                }
            }
            Ok(())
        });
    }
    command.spawn().ok()
}

/// The next run, when none is under way and something is to be done.
fn next() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.job.is_some() {
            return;
        }
        let verb = if s.tidy {
            Verb::Down
        } else if s.want && s.side == Side::Off {
            Verb::Up
        } else if !s.want && s.side == Side::Up {
            Verb::Down
        } else if s.watched && s.side == Side::Up && s.asked.is_none_or(|t| t.elapsed() >= WATCH_EVERY) {
            Verb::Status
        } else {
            return;
        };
        if verb == Verb::Up {
            if s.macs.is_none() {
                s.macs = macs();
            }
            s.link = false;
            s.address = None;
        }
        s.tidy = false;
        s.asked = Some(Instant::now());
        let child = spawn(&s, verb, true);
        if let Some(out) = child.as_ref().and_then(|c| c.stdout.as_ref()) {
            // SAFETY: fcntl on a pipe this process holds.
            unsafe {
                let fd = out.as_raw_fd();
                libc::fcntl(fd, libc::F_SETFL, libc::fcntl(fd, libc::F_GETFL) | libc::O_NONBLOCK);
            }
        }
        match child {
            Some(child) => s.job = Some(Job { child, start: Instant::now(), output: Vec::new(), failed: false, verb }),
            None => {
                qlog!("usb: the helper did not start");
                s.side = if verb == Verb::Down { Side::Off } else { Side::Refused(UsbWhy::Failed) };
            }
        }
    });
}

#[derive(Debug, PartialEq, Eq)]
enum Report {
    Off(Option<UsbWhy>),
    Up { link: bool, address: Option<FixedStr<16>> },
    Refused(UsbWhy),
}
/// The helper's report, whole and as it is written there, or None.
fn parse(bytes: &[u8]) -> Option<Report> {
    let text = std::str::from_utf8(bytes).ok()?;
    if !text.ends_with('\n') {
        return None; // (cut short)
    }
    let (mut state, mut why, mut link, mut lease, mut address) = (None, None, false, false, None);
    for line in text.lines() {
        let (k, v) = line.split_once('=')?;
        match k {
            "state" if state.is_none() => state = Some(v),
            "reason" => {
                why = Some(match v {
                    "busy" => UsbWhy::Busy,
                    "usbnet" => UsbWhy::OtherNetwork,
                    "unsupported" => UsbWhy::Unsupported,
                    _ => UsbWhy::Failed,
                })
            }
            "link" => link = v == "1",
            "lease" => lease = v == "1",
            "address" => {
                let ip: std::net::Ipv4Addr = v.parse().ok()?;
                let mut a = FixedStr::default();
                a.set(&ip.to_string());
                address = Some(a);
            }
            "interface" => {}
            _ => return None,
        }
    }
    match state? {
        "off" => Some(Report::Off(why)),
        "up" => Some(Report::Up { link: link && address.is_some(), address: address.filter(|_| lease) }),
        "refused" => Some(Report::Refused(why.unwrap_or(UsbWhy::Failed))),
        _ => None,
    }
}

fn drain(job: &mut Job) {
    let mut buf = [0; 256];
    loop {
        match job.child.stdout.as_mut().unwrap().read(&mut buf) {
            Ok(0) => break,
            Ok(n) if job.output.len() + n > MAX_OUTPUT => {
                job.failed = true;
                break;
            }
            Ok(n) => job.output.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                job.failed |= e.kind() != std::io::ErrorKind::WouldBlock;
                break;
            }
        }
    }
}

/// Takes the report of a run that has ended, ends one that takes too long, and starts the next.
pub fn usbnet_tick() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(job) = s.job.as_mut() else { return };
        drain(job);
        if job.failed || job.start.elapsed() > limit(job.verb) {
            qlog!("usb: the helper was ended (%s)", if job.failed { "its report cannot be read" } else { "it took too long" });
            let verb = job.verb;
            end_job(&mut s);
            finished(&mut s, verb, None);
            return;
        }
        if matches!(job.child.try_wait(), Ok(None)) {
            return;
        }
        drain(job);
        let job = s.job.take().unwrap();
        let report = if job.failed { None } else { parse(&job.output) };
        finished(&mut s, job.verb, report);
    });
    next();
}

fn finished(s: &mut State, verb: Verb, report: Option<Report>) {
    match (verb, report) {
        (Verb::Up | Verb::Status, Some(Report::Up { link, address })) => {
            s.side = Side::Up;
            s.link = link;
            s.address = address;
            if verb == Verb::Up {
                s.asked = None; // (a card that is up asks at once)
            }
        }
        (Verb::Up, Some(Report::Refused(why))) => s.side = Side::Refused(why),
        // The watcher ended it by itself: the port went back to its owner.
        (Verb::Status, Some(Report::Off(why))) => {
            s.side = Side::Refused(why.unwrap_or(UsbWhy::Failed));
            s.tidy = why.is_none();
        }
        (Verb::Up, _) => {
            s.side = Side::Refused(UsbWhy::Failed);
            s.tidy = true;
        }
        (Verb::Status, _) => {}
        // (a "down" that did not finish: the launcher's, as Grimoire ends, tries once more)
        (Verb::Down, _) => {
            if s.side == Side::Up {
                s.side = Side::Off;
            }
        }
    }
    if s.side != Side::Up {
        s.link = false;
        s.address = None;
    }
}

/// Grimoire ends: the cable goes down with it, in a run of the helper that nobody here waits for (the launcher does,
/// before the Kindle's own USB service goes on).
pub fn usbnet_free() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let busy = s.job.as_ref().is_some_and(|j| j.verb == Verb::Down);
        let undo = s.side == Side::Up || s.tidy || s.job.as_ref().is_some_and(|j| j.verb == Verb::Up);
        if busy {
            s.job = None; // (dropping the Child neither kills nor waits)
        } else {
            end_job(&mut s);
            if undo {
                let _ = spawn(&s, Verb::Down, false);
            }
        }
        *s = State::default();
    });
}

/// The headless runner's `live.usb`: the cable as the card would show it.
pub fn usbnet_probe() -> String {
    match usbnet_shown() {
        UsbNet::Off => "off".into(),
        UsbNet::Waiting => "waiting".into(),
        UsbNet::Connecting => "connecting".into(),
        UsbNet::Connected(ip) => format!("connected {}", ip.as_str()),
        UsbNet::Refused(UsbWhy::Busy) => "refused busy".into(),
        UsbNet::Refused(UsbWhy::OtherNetwork) => "refused usbnet".into(),
        UsbNet::Refused(UsbWhy::Unsupported) => "refused unsupported".into(),
        UsbNet::Refused(UsbWhy::Failed) => "refused failed".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn a_report_is_taken_whole_or_not_at_all() {
        let ip = |t: &str| {
            let mut a = FixedStr::default();
            a.set(t);
            a
        };
        let up = |link, address| Some(Report::Up { link, address });
        assert_eq!(parse(b"state=up\nlink=0\nlease=0\n"), up(false, None));
        assert_eq!(parse(b"state=up\nlink=1\nlease=0\naddress=192.168.15.244\ninterface=usb1\n"), up(true, None));
        assert_eq!(parse(b"state=up\nlink=1\nlease=1\naddress=192.168.15.244\ninterface=usb1\n"), up(true, Some(ip("192.168.15.244"))));
        assert_eq!(parse(b"state=up\nlink=1\nlease=1\n"), up(false, None));
        assert_eq!(parse(b"state=off\n"), Some(Report::Off(None)));
        assert_eq!(parse(b"state=off\nreason=busy\n"), Some(Report::Off(Some(UsbWhy::Busy))));
        for (word, why) in [("busy", UsbWhy::Busy), ("usbnet", UsbWhy::OtherNetwork), ("unsupported", UsbWhy::Unsupported), ("failed", UsbWhy::Failed), ("stopped", UsbWhy::Failed)] {
            assert_eq!(parse(format!("state=refused\nreason={word}\n").as_bytes()), Some(Report::Refused(why)));
        }
        assert_eq!(parse(b"state=refused\n"), Some(Report::Refused(UsbWhy::Failed)));
        for bad in [&b""[..], b"state=up", b"link=1\n", b"state=maybe\n", b"state=up\nstate=off\n", b"state=up\naddress=me\n", b"nonsense\n", b"state=up\nmore=1\n", b"\xff\n"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_adapters_addresses_are_random_and_locally_administered() {
        assert_eq!(macs_from(&[0xff; 12]), "fe:ff:ff:ff:ff:ff fe:ff:ff:ff:ff:fe");
        assert_eq!(macs_from(&[0; 12]), "02:00:00:00:00:00 02:00:00:00:00:01");
        for first in 0..=255u8 {
            let mut b = [7; 12];
            b[0] = first;
            b[6] = first.wrapping_mul(3);
            assert!(macs_ok(&macs_from(&b)));
        }
        let good = "02:00:00:00:00:01";
        for bad in ["", good, "02:00:00:00:00:01 02:00:00:00:00:01", "00:00:00:00:00:02 02:00:00:00:00:01", "03:00:00:00:00:02 02:00:00:00:00:01",
            "02:00:00:00:00:0G 02:00:00:00:00:01", "02:00:00:00:00 02:00:00:00:00:01", "02-00-00-00-00-02 02:00:00:00:00:01"] {
            assert!(!macs_ok(bad), "{bad}");
        }
    }

    /// A stand-in helper: writes its calls down, and answers with the files `VERB.sh` holds.
    struct Helper {
        root: PathBuf,
    }
    impl Helper {
        fn new(name: &str) -> Helper {
            let root = std::env::temp_dir().join(format!("usbnet-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let h = Helper { root };
            std::fs::write(h.path("helper.sh"), format!("cd '{}'\necho \"$1 $2 $([ \"$1\" = up ] && [ \"$3\" = {} ] && echo mine)\" >>calls\n[ \"$1\" != up ] || echo \"$GRIMOIRE_USB_MAC\" >>macs\n. ./$1.sh\n", h.root.display(), std::process::id())).unwrap();
            h.says("up", "printf 'state=up\\nlink=0\\nlease=0\\n'");
            h.says("down", "echo state=off");
            h.says("status", "printf 'state=up\\nlink=0\\nlease=0\\n'");
            std::fs::write(h.path("calls"), "").unwrap();
            // (a run of its own: its addresses are not looked for in this computer's own folder)
            usbnet_init(h.path("helper.sh").to_str());
            STATE.with(|s| s.borrow_mut().macs = Some("02:00:00:00:00:01 02:00:00:00:00:02".into()));
            h
        }
        fn path(&self, name: &str) -> PathBuf {
            Path::new(&self.root).join(name)
        }
        fn says(&self, verb: &str, text: &str) {
            std::fs::write(self.path(&format!("{verb}.sh")), format!("{text}\n")).unwrap();
        }
        fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(self.path("calls")).unwrap().lines().map(|l| l.trim_end().to_string()).collect()
        }
        /// Ticks as the app does, until `done`.
        fn until(&self, want: bool, done: impl Fn() -> bool) {
            let began = Instant::now();
            loop {
                usbnet_sync(want, 8090);
                usbnet_tick();
                if done() {
                    return;
                }
                assert!(began.elapsed() < Duration::from_secs(20), "calls: {:?}, shown: {:?}", self.calls(), usbnet_shown());
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        fn idle() -> bool {
            STATE.with(|s| s.borrow().job.is_none())
        }
    }
    impl Drop for Helper {
        fn drop(&mut self) {
            STATE.with(|s| end_job(&mut s.borrow_mut()));
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn it_is_up_exactly_while_it_is_wanted() {
        let h = Helper::new("wanted");
        assert!(usbnet_available());
        h.until(false, Helper::idle);
        assert!(h.calls().is_empty(), "with Live view off nothing runs");
        assert_eq!(usbnet_shown(), UsbNet::Off);
        h.until(true, || STATE.with(|s| s.borrow().side == Side::Up));
        assert_eq!(h.calls(), ["up 8090 mine"]);
        assert_eq!(std::fs::read_to_string(h.path("macs")).unwrap(), "02:00:00:00:00:01 02:00:00:00:00:02\n");
        assert_eq!(usbnet_shown(), UsbNet::Waiting);
        // Nobody looks at the card: nothing is asked.
        for _ in 0..20 {
            usbnet_sync(true, 8090);
            usbnet_tick();
        }
        assert_eq!(h.calls().len(), 1);
        h.until(false, || STATE.with(|s| s.borrow().side == Side::Off) && Helper::idle());
        assert_eq!(h.calls(), ["up 8090 mine", "down"]);
        assert_eq!(usbnet_shown(), UsbNet::Off);
        usbnet_init(None);
        assert!(!usbnet_available());
        usbnet_sync(true, 8090);
        assert_eq!(usbnet_shown(), UsbNet::Off, "a build without the helper has no cable");
    }

    #[test]
    fn the_card_hears_of_a_computer_and_of_the_port_going_back() {
        let h = Helper::new("card");
        h.says("status", "printf 'state=up\\nlink=1\\nlease=0\\naddress=192.168.15.244\\ninterface=usb1\\n'");
        usbnet_watch(true);
        h.until(true, || usbnet_shown() == UsbNet::Connecting);
        assert!(usbnet_owns("usb1") && !usbnet_owns("wlan0"));
        h.says("status", "printf 'state=up\\nlink=1\\nlease=1\\naddress=192.168.15.244\\ninterface=usb1\\n'");
        h.until(true, || matches!(usbnet_shown(), UsbNet::Connected(ip) if ip.as_str() == "192.168.15.244"));
        // The Kindle's USB service woke: the watcher gave the port back, and it is not taken again.
        h.says("status", "printf 'state=off\\nreason=busy\\n'");
        h.until(true, || usbnet_shown() == UsbNet::Refused(UsbWhy::Busy));
        assert!(!usbnet_owns("usb0"));
        let n = h.calls().len();
        for _ in 0..50 {
            usbnet_sync(true, 8090);
            usbnet_tick();
        }
        assert_eq!(h.calls().len(), n, "a refusal stands");
        // ... until the switch, or Live view, has been off.
        h.until(false, || usbnet_shown() == UsbNet::Off);
        h.until(true, || usbnet_shown() == UsbNet::Waiting && h.calls().len() > n);
        assert_eq!(h.calls().iter().filter(|c| c.starts_with("up")).count(), 2);
        assert!(!h.calls().iter().any(|c| c == "down"), "there was nothing left to undo");
        usbnet_free();
    }

    #[test]
    fn a_refusal_a_bad_report_and_a_run_that_hangs() {
        let h = Helper::new("bad");
        h.says("up", "printf 'state=refused\\nreason=usbnet\\n'; exit 3");
        h.until(true, || usbnet_shown() == UsbNet::Refused(UsbWhy::OtherNetwork));
        h.until(false, Helper::idle);
        assert_eq!(h.calls(), ["up 8090 mine"], "a refusal leaves nothing to undo");
        // What cannot be read may have left something: it is undone.
        h.says("up", "echo nonsense");
        h.until(true, || h.calls().last().is_some_and(|c| c == "down") && Helper::idle());
        assert_eq!(usbnet_shown(), UsbNet::Refused(UsbWhy::Failed));
        h.until(false, Helper::idle);
        // One that never comes back is ended with everything it started, and undone.
        h.says("up", "sleep 60 &\nwait");
        h.until(true, || h.calls().len() == 4);
        let began = Instant::now();
        usbnet_tick();
        assert!(began.elapsed() < Duration::from_millis(500), "the tick waits for nothing");
        STATE.with(|s| s.borrow_mut().job.as_mut().unwrap().start = Instant::now() - limit(Verb::Up) - Duration::from_secs(1));
        h.until(true, || h.calls().len() == 5 && Helper::idle());
        assert_eq!(h.calls()[4], "down");
        assert_eq!(usbnet_shown(), UsbNet::Refused(UsbWhy::Failed));
    }

    #[test]
    fn turned_off_while_it_starts_and_quick_turns() {
        let h = Helper::new("turns");
        h.says("up", "sleep 60");
        h.until(true, || h.calls().len() == 1);
        let began = Instant::now();
        h.until(false, || h.calls().last().is_some_and(|c| c == "down") && Helper::idle());
        assert!(began.elapsed() < Duration::from_secs(10), "the start under way was waited for");
        h.says("up", "printf 'state=up\\nlink=0\\nlease=0\\n'");
        for i in 0..30 {
            usbnet_sync(i % 2 == 0, 8090);
            usbnet_tick();
        }
        h.until(false, || Helper::idle() && STATE.with(|s| s.borrow().side == Side::Off));
        assert_eq!(h.calls().last().unwrap(), "down");
    }

    #[test]
    fn grimoires_end_leaves_the_undoing_to_a_run_nobody_waits_for() {
        let h = Helper::new("end");
        h.says("down", "sleep 0.3; echo done >>calls");
        h.until(true, || STATE.with(|s| s.borrow().side == Side::Up));
        let began = Instant::now();
        usbnet_free();
        assert!(began.elapsed() < Duration::from_millis(250));
        let began = Instant::now();
        while h.calls().last().is_none_or(|c| c != "done") {
            assert!(began.elapsed() < Duration::from_secs(10), "{:?}", h.calls());
            std::thread::sleep(Duration::from_millis(10));
        }
        // With nothing up it starts nothing.
        let n = h.calls().len();
        usbnet_init(h.path("helper.sh").to_str());
        usbnet_free();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(h.calls().len(), n);
    }
}
