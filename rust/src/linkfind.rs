//! Link discovery (Link to Napture): how a computer finds this Kindle on the LAN, and how the paired
//! computers hear that the Library changed.
//!
//! One UDP socket on port 47823, open while the link is on and the Kindle awake (link::set_enabled), read
//! non-blocking on the main loop: httpd_poll calls poll every pass while the server runs. There is no
//! thread of its own (rust/PORTING.md section 6: a child forked while another thread holds a lock finds it
//! held), and nothing wakes the Kindle for it: the main loop passes every 30 ms anyway.
//!
//! * link.rs's announcement (this Kindle's id, name, server port and public key) is broadcast as the socket
//!   opens and every ANNOUNCE_MS after.
//! * A probe is answered with the same announcement, sent to the address the probe came from.
//! * A change in the Library goes as link.rs's signed events, broadcast.
//!
//! link.rs makes the datagrams (they carry its keys); this module owns the socket and when each goes.

use crate::prelude::*;
use std::cell::RefCell;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

/// The UDP port the discovery announcements and probes use (both repositories agree on it).
pub const DISCOVERY_PORT: u16 = 47823;
const PROBE: &[u8] = b"GRIMOIRE-LINK-PROBE/1";
/// Autosave can change the Library every couple of seconds; one signal per burst is enough, and
/// the last change in the burst is still sent when it ends.
const EVENT_MIN_MS: u32 = 800;
/// An announcement this often (and one as the socket opens).
const ANNOUNCE_MS: u32 = 15000;
/// Datagrams read in one pass of the main loop at most (the rest wait in the socket for the next pass).
const READS_PER_POLL: usize = 16;
/// A port another program holds is tried again this often, while the link is on.
const BIND_RETRY_MS: u32 = 5000;

struct Find {
    /// the link is on and the Kindle awake (link::set_enabled)
    on: bool,
    /// the server's port the announcements name
    port: i32,
    socket: Option<UdpSocket>,
    /// where the socket is bound: 0.0.0.0:DISCOVERY_PORT (a test's own address in the tests)
    bind_to: SocketAddr,
    /// when the socket last could not be bound (tried again BIND_RETRY_MS after)
    bind_failed: Option<u32>,
    /// when the last announcement went (None: one is due now)
    announced: Option<u32>,
    /// the Library's generation the last change events went for
    sent_generation: u32,
    last_event: Option<u32>,
}

impl Default for Find {
    fn default() -> Self {
        Find {
            on: false,
            port: 8765,
            socket: None,
            bind_to: SocketAddr::from((Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT)),
            bind_failed: None,
            announced: None,
            sent_generation: 1,
            last_event: None,
        }
    }
}

thread_local! {
    static F: RefCell<Find> = RefCell::new(Find::default());
}
fn with<R>(f: impl FnOnce(&mut Find) -> R) -> R {
    F.with(|s| f(&mut s.borrow_mut()))
}

/// Discovery for the server's port while `on` (the link on and the Kindle awake), or none: called every
/// tick, it changes nothing when nothing changed. The socket opens at the next poll and closes here.
pub(crate) fn set_enabled(on: bool, port: i32) {
    let port = if (1024..=65535).contains(&port) { port } else { 8765 };
    with(|f| {
        if !on {
            if f.on {
                f.on = false;
                f.socket = None;
                f.bind_failed = None;
            }
            return;
        }
        if f.on && f.port == port {
            return;
        }
        f.on = true;
        f.port = port;
        f.announced = None; // (a new port is announced at once)
    });
}

/// One pass of the main loop while the server runs (httpd_poll): the socket opened if it is due, probes
/// answered, the announcement, the Library's change events. Never blocks.
pub(crate) fn poll(now: u32) {
    if !with(|f| f.on) {
        return;
    }
    if !with(|f| f.socket.is_some()) && !open(now) {
        return;
    }
    read_probes();
    announce(now);
    send_events(now);
}

/// link.rs's announcement (in the tests a fixed one: they never load or write the link's keys).
#[cfg(not(test))]
fn announcement(port: i32) -> Option<String> {
    crate::link::announcement(port)
}
#[cfg(test)]
fn announcement(port: i32) -> Option<String> {
    let _ = crate::link::announcement as fn(i32) -> Option<String>; // (named, never called here)
    Some(format!("GRIMOIRE-LINK/1 {{\"port\":{port}}}"))
}

fn open(now: u32) -> bool {
    let (failed, at) = with(|f| (f.bind_failed, f.bind_to));
    if failed.is_some_and(|t| now.wrapping_sub(t) < BIND_RETRY_MS) {
        return false;
    }
    let socket = UdpSocket::bind(at).and_then(|s| {
        s.set_nonblocking(true)?;
        s.set_broadcast(true)?;
        Ok(s)
    });
    match socket {
        Ok(s) => with(|f| {
            f.socket = Some(s);
            f.bind_failed = None;
            f.announced = None;
            true
        }),
        Err(e) => {
            if failed.is_none() {
                // (once while it stays so: it is tried again every few seconds)
                qlog!("link: discovery could not listen on %d (%s); trying again", at.port() as i32, &e.to_string());
            }
            with(|f| f.bind_failed = Some(now));
            false
        }
    }
}

fn read_probes() {
    let mut buf = [0u8; 512];
    for _ in 0..READS_PER_POLL {
        let got = with(|f| f.socket.as_ref().map(|s| s.recv_from(&mut buf)));
        let (n, from) = match got {
            Some(Ok(r)) => r,
            Some(Err(e)) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            // (WouldBlock: nothing more now; another error is the socket's, and the next pass tries again)
            _ => return,
        };
        if !buf[..n].starts_with(PROBE) {
            continue;
        }
        let port = with(|f| f.port);
        if let Some(text) = announcement(port) {
            with(|f| f.socket.as_ref().map(|s| s.send_to(text.as_bytes(), from)));
        }
    }
}

fn announce(now: u32) {
    let (due, port) = with(|f| (f.announced.is_none_or(|t| now.wrapping_sub(t) >= ANNOUNCE_MS), f.port));
    if !due {
        return;
    }
    with(|f| f.announced = Some(now));
    if let Some(text) = announcement(port) {
        let to = SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT));
        with(|f| f.socket.as_ref().map(|s| s.send_to(text.as_bytes(), to)));
    }
}

fn send_events(now: u32) {
    let generation = crate::store::library_generation();
    if with(|f| generation == f.sent_generation || f.last_event.is_some_and(|t| now.wrapping_sub(t) < EVENT_MIN_MS)) {
        return;
    }
    let messages = crate::link::library_event_messages();
    let to = [SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT))];
    with(|f| {
        if f.socket.as_ref().is_some_and(|s| send_each_twice(s, &messages, &to)) {
            f.sent_generation = generation;
            f.last_event = Some(now);
        }
    });
}

/// Each message to each address, twice: UDP may drop one, and the computer ignores a duplicate. Whether any
/// datagram was handed to the network.
fn send_each_twice(socket: &UdpSocket, messages: &[String], targets: &[SocketAddr]) -> bool {
    let mut sent = false;
    for _ in 0..2 {
        for to in targets {
            for message in messages {
                if socket.send_to(message.as_bytes(), to).is_ok() {
                    sent = true;
                }
            }
        }
    }
    sent
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn receiver() -> UdpSocket {
        let r = UdpSocket::bind(("127.0.0.1", 0)).expect("receiver");
        r.set_read_timeout(Some(Duration::from_millis(200))).expect("timeout");
        r
    }

    fn all(r: &UdpSocket) -> Vec<Vec<u8>> {
        let mut buf = [0u8; 2048];
        let mut got = Vec::new();
        while let Ok((n, _)) = r.recv_from(&mut buf) {
            got.push(buf[..n].to_vec());
        }
        got
    }

    /// Discovery on a test's own address (never the real port), the state as new, and nothing due to be
    /// broadcast (a test never sends to the LAN).
    fn fresh(now: u32) {
        with(|f| {
            *f = Find {
                bind_to: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
                announced: Some(now),
                sent_generation: crate::store::library_generation(),
                ..Find::default()
            }
        });
    }

    /// Each event link.rs makes goes out twice to each address (UDP may drop one; the computer ignores a
    /// duplicate), and nothing goes when there is no event to send (no computer paired).
    #[test]
    fn each_change_event_is_sent_twice() {
        let sender = UdpSocket::bind(("127.0.0.1", 0)).expect("sender");
        let r = receiver();
        let to = [r.local_addr().expect("address")];
        crate::link::test_pair_for_events(&[[7u8; 32]]);
        assert!(send_each_twice(&sender, &crate::link::library_event_messages(), &to));
        let got = all(&r);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], got[1]);
        crate::link::test_pair_for_events(&[]);
        assert!(!send_each_twice(&sender, &crate::link::library_event_messages(), &to));
        assert!(all(&r).is_empty());
    }

    /// The socket opens on the main loop's pass and closes when the link goes off; off and on again at once
    /// opens it again (no thread is left to hold the port, or to find a flag set back on).
    #[test]
    fn off_and_on_again_listens_again() {
        fresh(1000);
        poll(1000);
        assert!(with(|f| f.socket.is_none()), "off: no socket");
        set_enabled(true, 8765);
        with(|f| f.announced = Some(1000));
        poll(1000);
        assert!(with(|f| f.socket.is_some()));
        set_enabled(false, 8765);
        assert!(with(|f| f.socket.is_none()));
        set_enabled(true, 8765);
        poll(1030);
        assert!(with(|f| f.socket.is_some()));
        set_enabled(false, 8765);
    }

    /// A probe gets the announcement back, at the address it came from; anything else gets nothing.
    #[test]
    fn probes_are_answered_to_their_sender() {
        fresh(5000);
        set_enabled(true, 8765);
        with(|f| f.announced = Some(5000));
        poll(5000);
        let at = with(|f| f.socket.as_ref().map(|s| s.local_addr().expect("address"))).expect("open");
        let prober = receiver();
        prober.send_to(b"hello", at).expect("send");
        prober.send_to(PROBE, at).expect("send");
        std::thread::sleep(Duration::from_millis(30)); // (the datagrams in the socket's queue)
        poll(5010);
        let got = all(&prober);
        assert_eq!(got.len(), 1);
        assert!(got[0].starts_with(b"GRIMOIRE-LINK/1 {"));
        set_enabled(false, 8765);
    }
}
