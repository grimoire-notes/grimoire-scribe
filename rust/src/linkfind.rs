//! Link discovery (Link to Napture): how a computer finds this Kindle on the LAN, and how the paired
//! computers hear that the Library changed.
//!
//! One UDP socket on port 47823, open while the link is on and the Kindle awake (link::set_enabled), read
//! non-blocking on the main loop: httpd_poll calls poll every pass while the server runs. There is no
//! thread of its own (rust/PORTING.md section 6: a child forked while another thread holds a lock finds it
//! held), and nothing wakes the Kindle for it: the main loop passes every 30 ms anyway.
//!
//! * While the pairing card is open (pairing_window), link.rs's announcement (this Kindle's id, name,
//!   server port and public key) is broadcast as the card opens and every ANNOUNCE_MS after. Nothing else
//!   is ever broadcast, and nothing at all while the card is closed.
//! * A probe is answered with the same announcement, sent to the address the probe came from only, at most
//!   ANSWERS_PER_S a second: a paired computer finds a Kindle whose address changed this way.
//! * A change in the Library goes as link.rs's signed events, each paired computer's to the address it made
//!   signed requests from (peer_seen) and to no other, never broadcast; a computer forgotten gets none from then
//!   on (peer_forgotten).
//!
//! link.rs makes the datagrams (they carry its keys); this module owns the socket and when each goes.

use crate::prelude::*;
use std::cell::RefCell;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

/// The UDP port the discovery announcements and probes use (both repositories agree on it; the launcher
/// opens it on wlan0 beside the server's TCP port).
pub const DISCOVERY_PORT: u16 = 47823;
const PROBE: &[u8] = b"GRIMOIRE-LINK-PROBE/1";
/// Autosave can change the Library every couple of seconds; one signal per burst is enough, and
/// the last change in the burst is still sent when it ends.
const EVENT_MIN_MS: u32 = 800;
/// While the pairing card is open, an announcement this often (and one as it opens).
const ANNOUNCE_MS: u32 = 3000;
/// Probes answered in one second at most: a LAN host sending a flood of them gets this many answers, and the
/// main loop does no more work for it.
const ANSWERS_PER_S: u32 = 8;
/// Datagrams read in one pass of the main loop at most (the rest wait in the socket for the next pass).
const READS_PER_POLL: usize = 16;
/// A port another program holds is tried again this often, while the link is on.
const BIND_RETRY_MS: u32 = 5000;
/// The addresses change events go to: the last few paired computers seen, each at the address of its last signed
/// request, for a day after it.
const PEERS_MAX: usize = 4;
const PEER_KEEP_MS: i32 = 24 * 3600 * 1000;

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
    /// the pairing card is open (pairing_window)
    window: bool,
    /// when the last announcement went (None: one is due now)
    announced: Option<u32>,
    /// the Library's generation the last change events went for
    sent_generation: u32,
    last_event: Option<u32>,
    /// probes answered in the second `answers_at` began (now_ms / 1000)
    answers_at: u32,
    answers: u32,
    /// (paired computer's id, its address, when) of the paired computers seen, the newest last: one address for each
    /// computer, one computer for each address
    peers: Vec<(String, Ipv4Addr, u32)>,
}

impl Default for Find {
    fn default() -> Self {
        Find {
            on: false,
            port: 8765,
            socket: None,
            bind_to: SocketAddr::from((Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT)),
            bind_failed: None,
            window: false,
            announced: None,
            sent_generation: 1,
            last_event: None,
            answers_at: 0,
            answers: 0,
            peers: Vec::new(),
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
        f.announced = None; // (a new port is announced at once while the card is open)
    });
}

/// The pairing card is open (`open`) or closed: announcements are broadcast only while it is open, one as it
/// opens.
pub fn pairing_window(open: bool) {
    with(|f| {
        if open && !f.window {
            f.announced = None;
        }
        f.window = open;
    });
}

/// Whether announcements go out now (the pairing card's window is open): the scenarios' `linkui.link.announcing`.
#[cfg(feature = "sim")]
pub(crate) fn announcing() -> bool {
    with(|f| f.window)
}

/// Paired computer `peer` made a signed request from `ip` (httpd's link_peer_verified, after the signature
/// checks): its change events go there for a day, and no other computer's do.
pub(crate) fn peer_seen(peer: &str, ip: Ipv4Addr, now: u32) {
    with(|f| {
        f.peers.retain(|(p, a, _)| p != peer && *a != ip);
        f.peers.push((peer.to_string(), ip, now));
        if f.peers.len() > PEERS_MAX {
            f.peers.remove(0);
        }
    });
}

/// A paired computer was forgotten (None: every one, link.rs's forgotten): no change event goes to its address from
/// now on.
pub(crate) fn peer_forgotten(peer: Option<&str>) {
    with(|f| f.peers.retain(|(p, _, _)| peer.is_some_and(|q| q != p)));
}

/// One pass of the main loop while the server runs (httpd_poll): the socket opened if it is due, probes
/// answered, the card's announcement, the Library's change events. Never blocks.
pub(crate) fn poll(now: u32) {
    if !with(|f| f.on) {
        return;
    }
    if !with(|f| f.socket.is_some()) && !open(now) {
        return;
    }
    read_probes(now);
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

fn read_probes(now: u32) {
    let mut buf = [0u8; 512];
    for _ in 0..READS_PER_POLL {
        let got = with(|f| f.socket.as_ref().map(|s| s.recv_from(&mut buf)));
        let (n, from) = match got {
            Some(Ok(r)) => r,
            Some(Err(e)) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            // (WouldBlock: nothing more now; another error is the socket's, and the next pass tries again)
            _ => return,
        };
        if !buf[..n].starts_with(PROBE) || !answer_due(now) {
            continue;
        }
        let port = with(|f| f.port);
        if let Some(text) = announcement(port) {
            with(|f| f.socket.as_ref().map(|s| s.send_to(text.as_bytes(), from)));
        }
    }
}

/// Whether one more probe may be answered in this second.
fn answer_due(now: u32) -> bool {
    with(|f| {
        let second = now / 1000;
        if second != f.answers_at {
            f.answers_at = second;
            f.answers = 0;
        }
        f.answers += 1;
        f.answers <= ANSWERS_PER_S
    })
}

fn announce(now: u32) {
    let (due, port) = with(|f| (f.window && f.announced.is_none_or(|t| now.wrapping_sub(t) >= ANNOUNCE_MS), f.port));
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
    let Some(datagrams) = event_datagrams(now, generation) else { return };
    with(|f| {
        if let Some(s) = f.socket.as_ref() {
            send_each_twice(s, &datagrams);
        }
        f.sent_generation = generation;
        f.last_event = Some(now);
    });
}

/// The change events due now, if any are (None: the Library did not change, no computer's address is known, or
/// the last went less than EVENT_MIN_MS ago): each paired computer's own signed event, to that computer's address
/// alone.
fn event_datagrams(now: u32, generation: u32) -> Option<Vec<(SocketAddr, String)>> {
    let addrs = with(|f| {
        f.peers.retain(|&(_, _, t)| (now.wrapping_sub(t) as i32) < PEER_KEEP_MS);
        if generation == f.sent_generation || f.peers.is_empty() || f.last_event.is_some_and(|t| now.wrapping_sub(t) < EVENT_MIN_MS) {
            return None;
        }
        Some(f.peers.iter().map(|(p, a, _)| (p.clone(), SocketAddr::from((*a, DISCOVERY_PORT)))).collect::<Vec<_>>())
    })?;
    let messages = crate::link::library_event_messages();
    Some(addrs.into_iter().filter_map(|(p, to)| messages.iter().find(|(id, _)| *id == p).map(|(_, text)| (to, text.clone()))).collect())
}

/// Each datagram to its address, twice: UDP may drop one, and the computer ignores a duplicate. Whether any
/// datagram was handed to the network.
fn send_each_twice(socket: &UdpSocket, datagrams: &[(SocketAddr, String)]) -> bool {
    let mut sent = false;
    for _ in 0..2 {
        for (to, text) in datagrams {
            if socket.send_to(text.as_bytes(), to).is_ok() {
                sent = true;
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

    /// Discovery on a test's own address (never the real port), the state as new.
    fn fresh() {
        with(|f| *f = Find { bind_to: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), ..Find::default() });
    }

    /// Each event link.rs makes goes out twice to each address (UDP may drop one; the computer ignores a
    /// duplicate), and nothing goes when there is no event to send (no computer paired).
    #[test]
    fn each_change_event_is_sent_twice() {
        let sender = UdpSocket::bind(("127.0.0.1", 0)).expect("sender");
        let r = receiver();
        let to = [r.local_addr().expect("address")];
        crate::link::test_pair_for_events(&[[7u8; 32]]);
        let datagrams = |messages: Vec<(String, String)>| messages.into_iter().map(|(_, text)| (to[0], text)).collect::<Vec<_>>();
        assert!(send_each_twice(&sender, &datagrams(crate::link::library_event_messages())));
        let got = all(&r);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], got[1]);
        crate::link::test_pair_for_events(&[]);
        assert!(!send_each_twice(&sender, &datagrams(crate::link::library_event_messages())));
        assert!(all(&r).is_empty());
    }

    /// The socket opens on the main loop's pass and closes when the link goes off; off and on again at once
    /// opens it again (no thread is left to hold the port, or to find a flag set back on).
    #[test]
    fn off_and_on_again_listens_again() {
        fresh();
        poll(1000);
        assert!(with(|f| f.socket.is_none()), "off: no socket");
        set_enabled(true, 8765);
        poll(1000);
        assert!(with(|f| f.socket.is_some()));
        set_enabled(false, 8765);
        assert!(with(|f| f.socket.is_none()));
        set_enabled(true, 8765);
        poll(1030);
        assert!(with(|f| f.socket.is_some()));
        set_enabled(false, 8765);
    }

    /// A probe gets the announcement back, at the address it came from; a flood gets ANSWERS_PER_S answers a
    /// second; anything else gets nothing.
    #[test]
    fn probes_are_answered_to_their_sender_a_few_a_second() {
        fresh();
        set_enabled(true, 8765);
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
        for _ in 0..(ANSWERS_PER_S + 4) {
            prober.send_to(PROBE, at).expect("send");
        }
        std::thread::sleep(Duration::from_millis(30));
        poll(5020);
        poll(5030);
        assert_eq!(all(&prober).len(), ANSWERS_PER_S as usize - 1, "the first answer of this second was above");
        set_enabled(false, 8765);
    }

    /// Nothing is announced while the pairing card is closed; it is announced as the card opens, then every
    /// ANNOUNCE_MS, and no more once it closes.
    #[test]
    fn announcements_go_only_while_the_pairing_card_is_open() {
        fresh();
        set_enabled(true, 8765);
        pairing_window(false);
        poll(10_000);
        assert_eq!(with(|f| f.announced), None);
        pairing_window(true);
        poll(10_010);
        assert_eq!(with(|f| f.announced), Some(10_010));
        poll(10_010 + ANNOUNCE_MS - 1);
        assert_eq!(with(|f| f.announced), Some(10_010));
        poll(10_010 + ANNOUNCE_MS);
        assert_eq!(with(|f| f.announced), Some(10_010 + ANNOUNCE_MS));
        pairing_window(false);
        poll(10_010 + 3 * ANNOUNCE_MS);
        assert_eq!(with(|f| f.announced), Some(10_010 + ANNOUNCE_MS));
        set_enabled(false, 8765);
    }

    /// A change in the Library goes to the paired computers' addresses only, at most one burst per
    /// EVENT_MIN_MS; with no address known, nothing goes and no serial is used.
    #[test]
    fn change_events_go_to_paired_computers_only() {
        fresh();
        set_enabled(true, 8765);
        crate::link::test_pair_for_events(&[[7u8; 32]]);
        poll(20_000);
        crate::store::library_changed();
        poll(20_010);
        assert_eq!(with(|f| f.last_event), None, "no address known: nothing sent");
        peer_seen(&format!("{:016x}", 0), Ipv4Addr::LOCALHOST, 20_020);
        poll(20_030);
        assert_eq!(with(|f| (f.last_event, f.sent_generation)), (Some(20_030), crate::store::library_generation()));
        crate::store::library_changed();
        poll(20_030 + EVENT_MIN_MS - 1);
        assert_eq!(with(|f| f.last_event), Some(20_030));
        poll(20_030 + EVENT_MIN_MS);
        assert_eq!(with(|f| f.last_event), Some(20_030 + EVENT_MIN_MS));
        // a day after its last signed request, an address gets no more
        crate::store::library_changed();
        poll(20_020 + PEER_KEEP_MS as u32);
        assert!(with(|f| f.peers.is_empty()));
        crate::link::test_pair_for_events(&[]);
        set_enabled(false, 8765);
    }

    /// Each paired computer's change event goes to its own address alone, and a computer forgotten gets none from
    /// then on: Forget stops them at once, Forget all stops every one; a computer seen at another computer's old
    /// address takes it over.
    #[test]
    fn a_change_event_goes_to_its_own_computer_and_never_to_a_forgotten_one() {
        fresh();
        crate::link::test_pair_for_events(&[[7u8; 32], [9u8; 32]]);
        let (a, b) = (format!("{:016x}", 0), format!("{:016x}", 1));
        let (ip_a, ip_b) = (Ipv4Addr::new(10, 0, 0, 5), Ipv4Addr::new(10, 0, 0, 6));
        let mut now = 30_000;
        peer_seen(&a, ip_a, now);
        peer_seen(&b, ip_b, now);
        let mut due = || {
            crate::store::library_changed();
            now += EVENT_MIN_MS;
            let generation = crate::store::library_generation();
            let got = event_datagrams(now, generation).expect("due");
            with(|f| {
                f.sent_generation = generation;
                f.last_event = Some(now);
            });
            got
        };
        let sig = |text: &str| text[text.find("\"sig\":\"").expect("sig") + 7..].to_string();
        let got = due();
        assert_eq!(got.len(), 2, "one datagram for each computer, not each message to each address");
        let (to_a, to_b) = (&got[0], &got[1]);
        assert_eq!((to_a.0.ip(), to_b.0.ip()), (std::net::IpAddr::V4(ip_a), std::net::IpAddr::V4(ip_b)));
        assert_ne!(sig(&to_a.1), sig(&to_b.1), "each signed with its own computer's key");
        // A forgotten: nothing more to its address, at once
        assert!(crate::link::forget(&crate::link::PeerId(a.clone())));
        let got = due();
        assert!(got.len() == 1 && got[0].0.ip() == std::net::IpAddr::V4(ip_b), "{got:?}");
        // B at A's old address takes it over; Forget all leaves no address at all
        peer_seen(&b, ip_a, now);
        assert_eq!(with(|f| f.peers.iter().map(|(p, ip, _)| (p.clone(), *ip)).collect::<Vec<_>>()), vec![(b.clone(), ip_a)]);
        assert!(crate::link::forget_all());
        assert!(with(|f| f.peers.is_empty()));
        crate::store::library_changed();
        assert_eq!(event_datagrams(now + EVENT_MIN_MS, crate::store::library_generation()), None);
        crate::link::test_pair_for_events(&[]);
    }
}
