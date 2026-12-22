// Not a port of a C test: Live view over the USB cable (issue #644) through the whole app, with a stand-in for the
// launcher's helper that writes its calls down. The cable is up exactly while Live view, its switch and a Kindle that is
// awake want it, however Live view ends, and Grimoire's own end takes it down in a run nobody waits for; nothing is asked
// while the card is closed; the adapter's two hardware addresses are made once, kept in Grimoire's own folder, but not
// while the user writes, and are in no other file.
// (the external-platform build has no launcher)
#![cfg(not(feature = "external-platform"))]
mod testlib;
use grimoire::prelude::*;
use std::time::{Duration, Instant};
use testlib::*;

struct Run {
    a: App,
    /// the clock the app is given: it runs on by itself, and further at will
    ahead: u32,
    calls: String,
}
impl Run {
    fn new(settings: &str) -> Run {
        let root = store_root();
        let port = std::env::var("GRIMOIRE_TEST_PORT").ok().and_then(|p| p.parse::<i32>().ok()).unwrap_or(8765) + 40;
        check!(write_file_atomic(&format!("{root}/settings.ini"), format!("settings_version=6\nhttp_port={port}\n{settings}").as_bytes()) == 0);
        let calls = format!("{}/live-usb-calls-{}", tl_tmp(), std::process::id());
        let _ = std::fs::remove_file(&calls);
        let script = format!("{}/live-usb-{}.sh", tl_tmp(), std::process::id());
        let body = format!("echo \"$1 ${{2:-}} ${{GRIMOIRE_USB_MAC:-}}\" >>'{calls}'\ncase $1 in down) sleep 0.2; echo state=off; echo gone >>'{calls}' ;; *) printf 'state=up\\nlink=0\\nlease=0\\n' ;; esac\n");
        check!(write_file_atomic(&script, body.as_bytes()) == 0);
        std::env::set_var("GRIMOIRE_USB_SCRIPT", &script);
        let mut a = App::default();
        check!(app_init(&mut a, 1860, 2480, 300.0) == 0);
        Run { a, ahead: 0, calls }
    }
    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.calls).unwrap_or_default().lines().map(|l| l.split(' ').next().unwrap_or("").to_string()).filter(|l| l != "status").collect()
    }
    /// How often the helper was asked for the status.
    fn asked(&self) -> usize {
        std::fs::read_to_string(&self.calls).unwrap_or_default().lines().filter(|l| l.starts_with("status")).count()
    }
    fn tick(&mut self) {
        app_tick(&mut self.a, now_ms().wrapping_add(self.ahead));
        std::thread::sleep(Duration::from_millis(5));
    }
    /// Ticks as the main loop does until the helper has been asked for `want`, no more and no less.
    fn comes_to(&mut self, want: &str) -> bool {
        let until = Instant::now() + Duration::from_secs(15);
        while self.calls().join(" ") != want && Instant::now() < until {
            self.tick();
        }
        for _ in 0..20 {
            self.tick();
        }
        let got = self.calls().join(" ");
        if got != want {
            eprintln!("    wanted {want:?}, got {got:?}");
        }
        got == want
    }
}

fn the_cable_follows_live_view_however_it_ends() {
    let mut r = Run::new("");
    check!(r.a.settings.live_usb);
    check!(r.comes_to("")); // nothing of it before Live view is on
    live_view_open(&mut r.a);
    check!(live_on() && r.comes_to("up"));
    // Stop
    live_view_stop(&mut r.a, true);
    check!(r.comes_to("up down gone"));
    // ten minutes with nobody watching, the card closed
    live_view_open(&mut r.a);
    check!(r.comes_to("up down gone up"));
    check!(grimoire::share::share_back(&mut r.a));
    check!(live_on() && r.comes_to("up down gone up"));
    // (the status is the card's alone: each one is a program started from the thread that draws the pen's ink)
    let asked = r.asked();
    check!(asked > 0);
    let until = Instant::now() + Duration::from_millis(4500);
    while Instant::now() < until {
        r.tick();
    }
    check!(r.asked() == asked);
    r.ahead = LIVE_IDLE_OFF_MS + 60_000;
    check!(r.comes_to("up down gone up down gone") && !live_on());
    r.ahead = 0;
    // the switch, with Live view on
    live_view_open(&mut r.a);
    check!(r.comes_to("up down gone up down gone up"));
    r.a.settings.live_usb = false;
    check!(r.comes_to("up down gone up down gone up down gone") && live_on());
    r.a.settings.live_usb = true;
    check!(r.comes_to("up down gone up down gone up down gone up"));
    // Grimoire's end, Live view still on: it waits for nothing, and the cable goes all the same
    let began = Instant::now();
    app_shutdown(&mut r.a);
    check!(began.elapsed() < Duration::from_millis(1500));
    let mut left = 750;
    while !r.calls().join(" ").ends_with("up down gone") && left > 0 {
        left -= 1;
        std::thread::sleep(Duration::from_millis(20));
    }
    check!(r.calls().join(" ") == "up down gone up down gone up down gone up down gone");
}

fn the_switch_is_kept_off() {
    let mut r = Run::new("live_usb=0\n");
    check!(!r.a.settings.live_usb);
    live_view_open(&mut r.a);
    check!(live_on() && r.comes_to(""));
    live_view_stop(&mut r.a, false);
    app_shutdown(&mut r.a);
    std::thread::sleep(Duration::from_millis(100));
    check!(r.calls().is_empty());
}

fn the_adapters_addresses_are_made_once_and_kept_apart() {
    let state = format!("{}/live-usb-state-{}", tl_tmp(), std::process::id());
    let _ = std::fs::remove_dir_all(&state);
    std::env::set_var("GRIMOIRE_STATE", &state);
    // the file, by its place: Grimoire's own folder, the data root's in it, usb/mac
    let kept = || {
        let of = std::fs::read_dir(&state).into_iter().flatten().flatten().next()?.path();
        let tag = of.file_name()?.to_str()?;
        (tag.len() == 16 && tag.bytes().all(|b| b.is_ascii_hexdigit())).then(|| std::fs::read_to_string(of.join("usb/mac")).ok())?
    };
    let mut seen = Vec::new();
    for turn in 0..3 {
        if turn == 2 {
            // (never a quiet moment: written as Grimoire ends)
            let _ = std::fs::remove_dir_all(&state);
        }
        let mut r = Run::new("");
        live_view_open(&mut r.a);
        // The user writes: the file, which waits for the storage twice, is left for later.
        let until = Instant::now() + Duration::from_secs(15);
        while r.calls().join(" ") != "up" && Instant::now() < until {
            r.a.last_input = now_ms();
            r.tick();
        }
        check!(r.calls().join(" ") == "up" && kept().is_some() == (turn == 1));
        if turn == 0 {
            r.ahead = 2000;
            r.tick();
            r.ahead = 0;
            check!(kept().is_some());
        }
        let text = std::fs::read_to_string(&r.calls).unwrap_or_default();
        let up = text.lines().find(|l| l.starts_with("up ")).unwrap_or("").to_string();
        seen.push(up.splitn(3, ' ').nth(2).unwrap_or("").to_string());
        app_shutdown(&mut r.a);
        let until = Instant::now() + Duration::from_secs(15);
        while !r.calls().iter().any(|c| c == "gone") && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    check!(seen[0].len() == 35 && seen[0] == seen[1] && seen[1] != seen[2]);
    check!(kept().is_some_and(|t| t.trim_end() == seen[2]));
    // one file has them, and only this user can read it
    let mut found = Vec::new();
    let mut folders = vec![std::path::PathBuf::from(&state), std::path::PathBuf::from(store_root())];
    while let Some(d) = folders.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                folders.push(p);
            } else if std::fs::read(&p).is_ok_and(|b| String::from_utf8_lossy(&b).contains(&seen[2][..17])) {
                found.push(p);
            }
        }
    }
    check!(found.len() == 1 && found[0].starts_with(&state) && found[0].ends_with("usb/mac"));
    use std::os::unix::fs::PermissionsExt;
    check!(found.first().and_then(|p| std::fs::metadata(p).ok()).is_some_and(|m| m.permissions().mode() & 0o777 == 0o600));
    std::env::remove_var("GRIMOIRE_STATE");
    let _ = std::fs::remove_dir_all(&state);
}

#[test]
fn test_live_usb() {
    let r = format!("{}/live-usb-root-{}", tl_tmp(), std::process::id());
    let _ = std::fs::remove_dir_all(&r);
    check!(store_init(&r) == 0);
    std::env::set_var("GRIMOIRE_SIM_ADDRS", "wlan0=192.168.0.20");
    run!(the_cable_follows_live_view_however_it_ends);
    run!(the_switch_is_kept_off);
    run!(the_adapters_addresses_are_made_once_and_kept_apart);
    let _ = std::fs::remove_dir_all(&r);
    done();
}
