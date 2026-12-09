//! Link discovery (Link to Napture): the Kindle announces itself over UDP 47823 and answers probes, so a
//! paired computer never types an IP address, and tells the paired computers when the Library changes.
//!
//! link.rs makes the datagrams (the announcement and the signed change events: its keys); this module
//! owns the socket and the thread that sends them. The thread lives only while the link is on and the
//! Kindle is awake (link::set_enabled).

use crate::prelude::*;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::SeqCst};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The UDP port the discovery announcements and probes use (both repositories agree on it).
pub const DISCOVERY_PORT: u16 = 47823;
const PROBE: &[u8] = b"GRIMOIRE-LINK-PROBE/1";
/// Autosave can change the Library every couple of seconds; one signal per burst is enough, and
/// the last change in the burst is still sent when it ends.
const EVENT_MIN_MS: u32 = 800;

static DISCOVERY: AtomicBool = AtomicBool::new(false);
static ANNOUNCE_PORT: AtomicI32 = AtomicI32::new(8765);

/// Starts discovery for the server's port (once: a second call for the same port changes nothing), or
/// stops it.
pub(crate) fn set_enabled(on: bool, port: i32) {
    if !on {
        stop_discovery();
        return;
    }
    let port = if (1024..=65535).contains(&port) { port } else { 8765 };
    if DISCOVERY.load(SeqCst) {
        if ANNOUNCE_PORT.load(SeqCst) == port {
            return;
        }
        stop_discovery();
    }
    ANNOUNCE_PORT.store(port, SeqCst);
    DISCOVERY.store(true, SeqCst);
    std::thread::spawn(move || discovery_loop());
}

fn stop_discovery() {
    DISCOVERY.store(false, SeqCst);
}

/// When the Library last changed, as the link saw it; the discovery thread compares it with what
/// it has sent.
static SENT_GENERATION: AtomicU32 = AtomicU32::new(1);
static LAST_EVENT_MS: AtomicU32 = AtomicU32::new(0);

fn event_now_ms() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u32)
        .unwrap_or(0)
}

/// Sends one change event to every paired computer (link::library_event_messages). Returns whether a
/// datagram was handed to the network.
fn send_library_event(socket: &UdpSocket) -> bool {
    send_library_event_to(socket, SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT)))
}

/// The same event to one address (the LAN's broadcast in use; a test's own socket here).
fn send_library_event_to(socket: &UdpSocket, target: SocketAddr) -> bool {
    let messages = crate::link::library_event_messages();
    if messages.is_empty() {
        return false;
    }
    // Sent twice: UDP may drop one, and the computer ignores a duplicate.
    let mut sent = false;
    for _ in 0..2 {
        for message in &messages {
            if socket.send_to(message.as_bytes(), target).is_ok() {
                sent = true;
            }
        }
    }
    sent
}

fn discovery_loop() {
    let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
        Ok(socket) => socket,
        Err(e) => {
            qlog!("link: discovery could not listen on %d: %s", DISCOVERY_PORT as i32, &e.to_string());
            return;
        }
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(400)));
    let mut last_announce = Instant::now() - Duration::from_secs(60);
    let mut buf = [0u8; 2048];

    while DISCOVERY.load(SeqCst) {
        if last_announce.elapsed() >= Duration::from_secs(15) {
            if let Some(text) = crate::link::announcement(ANNOUNCE_PORT.load(SeqCst)) {
                let _ = socket.send_to(text.as_bytes(), (Ipv4Addr::BROADCAST, DISCOVERY_PORT));
            }
            last_announce = Instant::now();
        }
        match socket.recv_from(&mut buf) {
            Ok((n, from)) => {
                if buf[..n].starts_with(PROBE) {
                    if let Some(text) = crate::link::announcement(ANNOUNCE_PORT.load(SeqCst)) {
                        let target: SocketAddr = from;
                        let _ = socket.send_to(text.as_bytes(), target);
                    }
                }
            }
            Err(e) => match e.kind() {
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => {}
                _ => break,
            },
        }
        // A change in the Library goes to the paired computers now, not at their shelf's next
        // poll. A burst is coalesced, but the end of it is still sent.
        let generation = crate::store::library_generation();
        if generation != SENT_GENERATION.load(SeqCst) {
            let now = event_now_ms();
            let last = LAST_EVENT_MS.load(SeqCst);
            if last == 0 || now.wrapping_sub(last) >= EVENT_MIN_MS {
                if send_library_event(&socket) {
                    SENT_GENERATION.store(generation, SeqCst);
                    LAST_EVENT_MS.store(now, SeqCst);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each event link.rs makes goes out twice (UDP may drop one; the computer ignores a duplicate),
    /// and nothing goes when there is no event to send (no computer paired).
    #[test]
    fn each_change_event_is_sent_twice() {
        let sender = UdpSocket::bind(("127.0.0.1", 0)).expect("sender");
        let receiver = UdpSocket::bind(("127.0.0.1", 0)).expect("receiver");
        receiver.set_read_timeout(Some(Duration::from_millis(200))).expect("timeout");
        let to = receiver.local_addr().expect("address");
        crate::link::test_pair_for_events(&[[7u8; 32]]);
        assert!(send_library_event_to(&sender, to));
        let mut buf = [0u8; 2048];
        let mut got = Vec::new();
        while let Ok((n, _)) = receiver.recv_from(&mut buf) {
            got.push(buf[..n].to_vec());
        }
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], got[1]);
        crate::link::test_pair_for_events(&[]);
        assert!(!send_library_event_to(&sender, to));
        assert!(receiver.recv_from(&mut buf).is_err());
    }
}
