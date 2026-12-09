//! Link to Napture: a paired computer reads this Kindle's notebooks without the Share screen.
//!
//! Share and Live view keep the server up only while their screen is open, and their pairing is a
//! one-session code. A link is the opposite: a device (Napture, in another repository) pairs once,
//! with a code shown here, and stays paired across restarts. The pair is a key, not a token, so the
//! computer's requests are signed (HMAC-SHA256) rather than carrying a session cookie.
//!
//! The shape is Syncthing's, scaled down to two devices:
//!
//! * The key file (`state` in Grimoire's own folder, userfonts::own_state_folder: /var/local/grimoire on
//!   the Kindle, never the storage a computer reads over USB) holds this device's X25519 secret and the
//!   paired computers' public keys and derived link keys; nothing else is needed to answer after a restart.
//! * Discovery (linkfind.rs, read on the main loop) announces the Kindle over UDP 47823
//!   (`GRIMOIRE-LINK/1 {...}`) while the pairing card is open and answers probes, so the computer never
//!   types an IP address.
//! * Pairing starts on the Kindle: the pairing card (pair_card_open) makes a 6-digit code for its
//!   whole life; a computer asks (`POST /link/pair/begin`, refused with no card open), the card shows
//!   the code, and the computer sends it back (`POST /link/pair/finish`) with its X25519 key. The code
//!   is never toasted or logged, and five wrong codes end the card and lock pairing for 30 s.
//! * Signed requests carry `X-Grimoire-Id`, `X-Grimoire-Ts`, `X-Grimoire-Nonce` and
//!   `X-Grimoire-Sig` over the method, the path, the timestamp, the nonce and the body's SHA-256.
//! * When the Library changes, a signed UDP event goes to the paired computers, so their shelf
//!   reads the new listing at once instead of waiting for its poll.
//!
//! The server side lives in httpd.rs (`HTTPD_LINK`) and linkhttp.rs (`/link/*`), discovery's sockets in
//! linkfind.rs; this module owns the keys, pairs, pairing state, signatures and discovery's datagrams. There is no relay here: across networks the
//! computer needs a VPN (Tailscale, say) or a relay, which is a server, not this app.

use crate::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const ANNOUNCEMENT_PREFIX: &str = "GRIMOIRE-LINK/1 ";
pub const PROTOCOL_VERSION: i32 = 1;
/// How long a pairing card stays open by itself: long enough to type its code on a computer.
const CARD_MS: u32 = 300_000;
/// A signed request's timestamp may be this far off before it is refused.
const CLOCK_SKEW_S: i64 = 300;
/// Nonces remembered for replay refusal: enough for every request of a CLOCK_SKEW_S window at Napture's busiest
/// (a shelf of covers, a notebook's pages, Live view), 32 bytes each. Should more come, the computer that holds the
/// most of them gives up its oldest, and no request of that computer signed at or before its time is taken from then
/// on (`seen_floors`), so a nonce that left the list cannot come back while its time is still in the window; one
/// computer's flood raises its own floor, never another's.
const SEEN_MAX: usize = 4096;
/// Wrong codes a card takes (Share's rule, pair.rs): the fifth ends the card and locks pairing for
/// PAIR_LOCK_MS, so six digits cannot be guessed one by one.
const CARD_MISSES: u32 = 5;
const PAIR_LOCK_MS: u32 = 30_000;
/// A change in the Library is sent to the paired computers as this datagram.
const EVENT_PREFIX: &str = "GRIMOIRE-LINK-EVENT/1 ";

/// One paired computer. Its link key is zeroed when it goes (Drop), and it is never cloned: no copy of the key is
/// left in memory that is freed or that a forked child inherits (peers_push, peers_retain keep the list's own).
struct Peer {
    id: String,
    name: String,
    /// the computer's X25519 public key, 32 bytes
    pubkey: [u8; 32],
    /// the link key both sides derived at pairing
    key: [u8; 32],
    /// when it paired, and when it last made a signed request (seconds since 1970; 0 for never)
    paired_at: i64,
    last_seen: i64,
}

impl Drop for Peer {
    fn drop(&mut self) {
        zero(&mut self.key);
    }
}

/// The paired computers' list grows only here: when it is full, its Peers move to a list twice as large and the old
/// one is zeroed before it is freed (a Vec's own growth would free it with every key in it).
fn peers_push(peers: &mut Vec<Peer>, peer: Peer) {
    if peers.len() == peers.capacity() {
        let mut grown = Vec::with_capacity((peers.capacity() * 2).max(8));
        grown.extend(peers.drain(..));
        zero_spare(peers);
        *peers = grown;
    }
    peers.push(peer);
}

/// Peers leave the list only here: retain drops each that goes (its key zeroed) and moves the rest down, and the
/// copies the move left past the list's end are zeroed.
fn peers_retain(peers: &mut Vec<Peer>, keep: impl FnMut(&Peer) -> bool) {
    peers.retain(keep);
    zero_spare(peers);
}

/// Zeros over a list's spare capacity: the bytes past its length, which hold what moved or went from there.
fn zero_spare(peers: &mut Vec<Peer>) {
    let spare = peers.spare_capacity_mut();
    let n = std::mem::size_of_val(spare);
    // SAFETY: the spare capacity is the Vec's own allocation past its length, n bytes, which it holds as
    // uninitialised: zeros written there are never read as a Peer, and nothing else points into it.
    unsafe { zero_raw(spare.as_mut_ptr() as *mut u8, n) };
}

/// zero, for memory held by pointer.
///
/// # Safety
/// `p` points to `n` writable bytes nothing else uses meanwhile.
unsafe fn zero_raw(p: *mut u8, n: usize) {
    for i in 0..n {
        // SAFETY: i < n, within the caller's n writable bytes.
        unsafe { std::ptr::write_volatile(p.add(i), 0) };
    }
    std::sync::atomic::compiler_fence(SeqCst);
}

/// The stack under the caller, zeroed: the frames a hash or a key exchange used below it (its words, a key's pads,
/// a shared secret's copies) are left with nothing in them for a child forked later to inherit.
#[inline(never)]
fn scrub_stack() {
    let mut below = [0u8; 4096];
    zero(&mut below);
    std::hint::black_box(&below);
}

/// The pairing card (pair_card_open): open on the Kindle, with the code made as it opened.
#[derive(Default)]
struct Card {
    open: bool,
    /// the card's code, ASCII digits, made as it opened and kept until it ends
    code: [u8; 6],
    opened_at: u32,
    /// the computer that asked to pair (`POST /link/pair/begin`), the newest ask
    asked: Option<Asked>,
    /// wrong codes this card has taken
    misses: u32,
    /// the computer that paired, by its name: the card is done
    paired: Option<String>,
}

/// A computer's ask to pair: the session it finishes with, who it says it is and its key.
struct Asked {
    session: String,
    client_id: String,
    client_name: String,
    client_pub: [u8; 32],
}

struct State {
    /// this Kindle's X25519 secret (32 bytes)
    secret: [u8; 32],
    /// its public key, worked out once from it (ensure_loaded)
    public: Option<[u8; 32]>,
    id: String,
    name: String,
    peers: Vec<Peer>,
    card: Card,
    /// five wrong codes: no card opens and no ask is taken until then (ms)
    locked_until: Option<u32>,
    /// this run's name for a stream of change events: a restart starts a new one, so the computer
    /// does not take the counter going back to 1 for a replay
    event_boot: String,
    /// the nonces of the window: (a digest of the computer's id and the nonce, the time the request was signed, the
    /// computer's tag: peer_tag)
    seen: Vec<([u8; 16], i64, [u8; 8])>,
    /// for each computer whose nonce left the list while still in the window, the newest such time: no request of
    /// that computer signed at or before it is taken
    seen_floors: Vec<([u8; 8], i64)>,
    /// a paired computer's ask to watch Live view, on the Kindle until it is answered (live_pending)
    watch: Option<WatchAsk>,
    loaded: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// When the app last tried to take the server for the link (ms), so a busy port is retried every
/// few seconds instead of every loop.
static SERVER_TRY_MS: AtomicU32 = AtomicU32::new(0);

/// True at most once every 5 s: when the app may try to start the link's server again.
pub fn server_due(now: u32) -> bool {
    let last = SERVER_TRY_MS.load(SeqCst);
    if now.wrapping_sub(last) < 5000 && last != 0 {
        return false;
    }
    SERVER_TRY_MS.store(now, SeqCst);
    true
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(State {
            secret: [0u8; 32],
            public: None,
            id: String::new(),
            // (the platform's own name for the device: "Kindle" on the Kindle, the Supernote's on the Supernote)
            name: sys_device_name().to_string(),
            peers: Vec::new(),
            card: Card::default(),
            locked_until: None,
            event_boot: hex(&random_bytes(8).unwrap_or_else(|| vec![0x5a; 8])),
            seen: Vec::new(),
            seen_floors: Vec::new(),
            watch: None,
            loaded: false,
        });
    }
    f(guard.as_mut().unwrap())
}

fn now_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// --- Bytes: hex, base64, randomness, SPKI ------------------------------------

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 15) as usize] as char);
    }
    out
}

/// `bytes` as hex, at the end of `out` (with no String of its own left behind: a key's hex goes only where it is
/// wanted, and is zeroed there).
fn push_hex(out: &mut String, bytes: &[u8]) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 15) as usize] as char);
    }
}

/// Overwrites `bytes` with zeros, in a way the compiler keeps (a buffer that held a key, before it is freed).
fn zero(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // SAFETY: b is a valid, aligned &mut u8 of the slice we hold mutably.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    std::sync::atomic::compiler_fence(SeqCst);
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    let digit = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks(2) {
        out.push(digit(pair[0])? << 4 | digit(pair[1])?);
    }
    Some(out)
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        } as u32;
        acc = (acc << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

fn random_bytes(n: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; n];
    if crate::util::random_fill(&mut out) {
        Some(out)
    } else {
        None
    }
}

/// An X25519 public key as the SubjectPublicKeyInfo DER Napture sends and reads.
const SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00,
];

fn spki_wrap(key: &[u8; 32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(SPKI_PREFIX.len() + 32);
    out.extend_from_slice(&SPKI_PREFIX);
    out.extend_from_slice(key);
    out
}

fn spki_unwrap(der: &[u8]) -> Option<[u8; 32]> {
    if der.len() != SPKI_PREFIX.len() + 32 || der[..SPKI_PREFIX.len()] != SPKI_PREFIX {
        return None;
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&der[SPKI_PREFIX.len()..]);
    Some(key)
}

// --- HMAC-SHA256, HKDF and X25519 -------------------------------------------

/// HMAC-SHA256 with nothing of the key left anywhere after it: its pads are on the stack and zeroed, the two hashers
/// are wiped (their state after a pad is as good as the key), and the stack their words used is scrubbed. No heap.
fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    use crate::sha256::Sha256;
    let mut block = [0u8; 64];
    if key.len() > 64 {
        let mut long = Sha256::new();
        long.update(key);
        block[..32].copy_from_slice(&long.finish_wiped());
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut pad = [0u8; 64];
    for i in 0..64 {
        pad[i] = block[i] ^ 0x36;
    }
    let mut h = Sha256::new();
    h.update(&pad);
    for part in parts {
        h.update(part);
    }
    let mut inner = h.finish_wiped();
    for i in 0..64 {
        pad[i] = block[i] ^ 0x5c;
    }
    let mut h = Sha256::new();
    h.update(&pad);
    h.update(&inner);
    let out = h.finish_wiped();
    zero(&mut block);
    zero(&mut pad);
    zero(&mut inner);
    scrub_stack();
    out
}

fn hmac_hex(key: &[u8], parts: &[&[u8]]) -> String {
    hex(&hmac(key, parts))
}

/// Equality that inspects every byte: a signature check does not say where it first differed.
fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    std::hint::black_box(diff) == 0
}

/// HKDF-SHA256 (RFC 5869) for one 32-byte output, as Napture's crypto.hkdfSync does it.
fn hkdf_sha256(shared: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
    let mut prk = hmac(salt, &[shared]);
    let key = hmac(&prk, &[info, &[0x01]]);
    zero(&mut prk);
    key
}

fn x25519_public(secret: &[u8; 32]) -> Option<[u8; 32]> {
    use x25519_dalek::{PublicKey, StaticSecret};
    let secret = StaticSecret::from(*secret);
    Some(PublicKey::from(&secret).to_bytes())
}

fn x25519_shared(secret: &[u8; 32], peer: &[u8; 32]) -> Option<[u8; 32]> {
    use x25519_dalek::{PublicKey, StaticSecret};
    let secret = StaticSecret::from(*secret);
    let shared = secret.diffie_hellman(&PublicKey::from(*peer));
    if shared.as_bytes().iter().all(|&b| b == 0) {
        return None;
    }
    Some(*shared.as_bytes())
}

fn device_id(public: &[u8; 32]) -> String {
    hex(&crate::sha256::sha256(public)[..8])
}


// --- The key file -----------------------------------------------------------

/// The key file: its name in Grimoire's own folder (`link`, userfonts::own_state_folder), and its first line. Then
/// `device <id> <secret>`, and `peer <id> <link key> <public key> <paired at> <last seen> <name>` for each paired
/// computer (keys in hex, the public key as base64 SPKI, times in seconds since 1970, 0 for none).
const KEYS_FILE: &str = "state";
const KEYS_HEAD: &str = "# grimoire-link 2: this device's key and the computers paired with it";
/// The file is small: one line a computer.
const KEYS_MAX: usize = 64 * 1024;

/// Where builds before 2.4 kept the keys: the data root's `.link`, which on the Kindle is the storage a computer
/// reads and writes over USB. A build with no folder of its own (a computer's, GRIMOIRE_STATE unset) still keeps
/// them there, owner-only.
fn root_keys_dir() -> String {
    format!("{}/.link", crate::store::store_root())
}

/// The key file's bytes, None when there is none (or it cannot be read as Grimoire's own).
fn keys_read() -> Option<Vec<u8>> {
    match crate::userfonts::own_state_folder("link", false) {
        Some(Ok(dir)) => crate::userfonts::own_file_read(&dir, KEYS_FILE, KEYS_MAX),
        Some(Err(_)) => None,
        None => std::fs::read(format!("{}/{KEYS_FILE}", root_keys_dir())).ok().filter(|b| b.len() <= KEYS_MAX),
    }
}

/// Writes the key file whole, at once, mode 0600 from its creation. False when it is not kept.
fn keys_write(text: &str) -> bool {
    match crate::userfonts::own_state_folder("link", true) {
        Some(Ok(dir)) => crate::userfonts::own_file_write(&dir, KEYS_FILE, text.as_bytes()),
        Some(Err(why)) => {
            qlog!("link: the keys cannot be kept: Grimoire's own folder %s", why);
            false
        }
        None => root_keys_write(text),
    }
}

/// A computer's build with no folder of its own: `<data root>/.link/state`, the folder 0700, the file written to a
/// `.tmp` made afresh with mode 0600, synced and renamed.
fn root_keys_write(text: &str) -> bool {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let dir = root_keys_dir();
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir);
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let (path, tmp) = (format!("{dir}/{KEYS_FILE}"), format!("{dir}/{KEYS_FILE}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    let wrote = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&tmp)
        .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()));
    if wrote.is_ok() && std::fs::rename(&tmp, &path).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&tmp);
    qlog!("link: could not write the keys under the data root");
    false
}

/// The key file a build before 2.4 kept in the storage (on the Kindle, where a computer reads and writes it over
/// USB) is wiped, never moved: whoever had the storage for a minute may have copied it or added a computer of their
/// own to it, so nothing in it is trusted, and the computers paired with it pair again. Its bytes are overwritten
/// with zeros and synced before it is removed. Only where the keys have a folder of their own: elsewhere that file
/// is where they still live.
fn root_keys_wipe() {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if crate::userfonts::own_state_folder("link", false).is_none() {
        return;
    }
    let dir = root_keys_dir();
    let mut wiped = false;
    for name in [KEYS_FILE, "state.tmp"] {
        let path = format!("{dir}/{name}");
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if meta.is_file() {
            let zeros = vec![0u8; (meta.len() as usize).min(KEYS_MAX)];
            if let Ok(mut f) = std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC).open(&path) {
                let _ = f.write_all(&zeros).and_then(|()| f.sync_all());
            }
        }
        wiped |= std::fs::remove_file(&path).is_ok();
    }
    let _ = std::fs::remove_dir(&dir);
    if wiped {
        qlog!("link: the key file kept in the storage before 2.4 is wiped; computers paired with it pair again");
    }
}

/// Reads the keys once (wiping a key file left in the storage first), and makes this device's key when there is
/// none.
fn ensure_loaded() {
    if with_state(|s| std::mem::replace(&mut s.loaded, true)) {
        return;
    }
    cores_off();
    root_keys_wipe();
    let mut read = keys_read().unwrap_or_default();
    let text = std::str::from_utf8(&read).unwrap_or("");
    with_state(|s| {
        let mut lines = text.lines();
        if lines.next() == Some(KEYS_HEAD) {
            for line in lines {
                keys_line(s, line);
            }
        }
        if s.secret.iter().all(|&b| b == 0) {
            if let Some(mut bytes) = random_bytes(32) {
                s.secret.copy_from_slice(&bytes);
                zero(&mut bytes);
            }
            s.id.clear();
        }
        // (the public key, worked out once: an announcement or a pairing reads it, never the secret again)
        s.public = x25519_public(&s.secret);
        if s.id.is_empty() {
            if let Some(public) = s.public {
                s.id = device_id(&public);
            }
        }
        if !text.starts_with(KEYS_HEAD) {
            save_locked(s);
        }
    });
    zero(&mut read);
}

/// Core dumps off for this process once it holds the link's secret (the soft limit; a debugger may raise it): a
/// crash must not write the keys into a file. Grimoire reads no core file; a crash is in grimoire.log.
fn cores_off() {
    #[cfg(unix)]
    {
        let mut was = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        // SAFETY: getrlimit writes one rlimit into was, which we own; setrlimit reads one from r.
        unsafe {
            if libc::getrlimit(libc::RLIMIT_CORE, &mut was) == 0 && was.rlim_cur != 0 {
                let r = libc::rlimit { rlim_cur: 0, rlim_max: was.rlim_max };
                libc::setrlimit(libc::RLIMIT_CORE, &r);
            }
        }
    }
}

/// In a forked child, right after the fork (childcaps.rs's child_caps_apply, which every child that runs on
/// without an exec calls: Share's renders, Live view's viewers, the background jobs; bluetooth.rs's request
/// child calls it itself; every other child execs at once, and test_sec_invariants lists them): this copy of the link's
/// secrets is zeroed, so nothing a child parses (a notebook, a PDF, a viewer's socket) can read them out of its
/// memory. No child signs or checks a request (a link render is checked in the UI process before it is queued),
/// and none reads the key file again.
pub(crate) fn wipe_in_child() {
    with_state(|s| {
        zero(&mut s.secret);
        for peer in &mut s.peers {
            zero(&mut peer.key);
        }
        s.peers.clear();
        zero_spare(&mut s.peers);
        zero(&mut s.card.code);
        s.card = Card::default();
        s.seen.clear();
        s.watch = None;
        s.loaded = true;
    });
}

/// Takes one line of the key file into the state (a line that does not read is left out).
fn keys_line(s: &mut State, line: &str) {
    let hex_id = |id: &str| id.len() >= 16 && id.len() <= 64 && id.bytes().all(|c| c.is_ascii_hexdigit());
    let mut parts = line.splitn(7, ' ');
    match parts.next() {
        Some("device") => {
            let (Some(id), Some(secret)) = (parts.next(), parts.next()) else { return };
            if let Some(mut bytes) = unhex(secret) {
                if bytes.len() == 32 && hex_id(id) {
                    s.secret.copy_from_slice(&bytes);
                    s.id = id.to_string();
                }
                zero(&mut bytes);
            }
        }
        Some("peer") => {
            let (Some(id), Some(key), Some(public), Some(paired_at), Some(last_seen)) = (parts.next(), parts.next(), parts.next(), parts.next(), parts.next()) else { return };
            let name = parts.next().unwrap_or("").trim();
            let Some(mut key) = unhex(key) else { return };
            let mut link_key = [0u8; 32];
            let len = key.len();
            if len == 32 {
                link_key.copy_from_slice(&key);
            }
            zero(&mut key);
            let Some(pubkey) = unbase64(public).and_then(|der| spki_unwrap(&der)) else { return };
            if len != 32 || !hex_id(id) || s.peers.iter().any(|p| p.id == id) {
                zero(&mut link_key);
                return;
            }
            let peer = Peer {
                id: id.to_string(),
                name: if name.is_empty() { "Napture".to_string() } else { name.to_string() },
                pubkey,
                key: link_key,
                paired_at: paired_at.parse().unwrap_or(0),
                last_seen: last_seen.parse().unwrap_or(0),
            };
            zero(&mut link_key);
            peers_push(&mut s.peers, peer);
        }
        _ => {}
    }
}

/// Writes the key file from the state. False when it was not kept.
fn save_locked(s: &State) -> bool {
    // (all of it in one buffer, made big enough at once, and zeroed once written: no copy of a key's hex is left
    // in freed memory for a forked child to find)
    let room = 256 + s.peers.iter().map(|p| 256 + p.name.len()).sum::<usize>();
    let mut text = String::with_capacity(room);
    text.push_str(KEYS_HEAD);
    text.push_str("\ndevice ");
    text.push_str(&s.id);
    text.push(' ');
    push_hex(&mut text, &s.secret);
    text.push('\n');
    for peer in &s.peers {
        let name = peer.name.split(['\n', '\r']).next().unwrap_or("Napture");
        text.push_str("peer ");
        text.push_str(&peer.id);
        text.push(' ');
        push_hex(&mut text, &peer.key);
        text.push(' ');
        text.push_str(&base64(&spki_wrap(&peer.pubkey)));
        text.push_str(&format!(" {} {} {name}\n", peer.paired_at, peer.last_seen));
    }
    let kept = keys_write(&text);
    zero(&mut text.into_bytes());
    kept
}

// --- Pairing: the card on the Kindle ------------------------------------------

/// Where the pairing card is (pair_card_state).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PairPhase {
    /// open, and no computer has asked yet: Napture's Link button asks
    Waiting,
    /// a computer asked: the code to type there, six ASCII digits, the same for the card's whole life
    Code { code: [u8; 6] },
    /// five wrong codes: no card opens and no computer may ask until `until` (ms, the clock `now` is read on);
    /// the card has ended
    Locked { until: u32 },
    /// a computer paired: its name (as it gave it, control and bidi characters removed)
    Paired { name: String },
    /// the card is over (closed, timed out, or locked and the lock over)
    Ended,
}

/// The pairing card as it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairCard {
    pub phase: PairPhase,
    /// the computer that asked to pair, by its name, once one has (the newest ask)
    pub peer_name: Option<String>,
    /// when the card (or the lock) ends by itself, ms on the clock `now` is read on; 0 when it has ended
    pub ends_at: u32,
}

/// Why a computer's pairing request was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairRefused {
    /// no pairing card is open on the Kindle (or its computer has paired already)
    NoCard,
    /// five wrong codes: pairing is locked for a while
    Locked,
    /// the request does not read (an id, a key), or the code, the session or the key is not the card's
    Wrong,
}

/// A name a computer gave, as it is shown: control and bidi characters out (upload::unseen), 64 characters.
fn shown_name(name: &str) -> String {
    let name: String = name.chars().filter(|&c| !c.is_control() && !crate::upload::unseen(c)).take(64).collect();
    if name.trim().is_empty() {
        "Napture".to_string()
    } else {
        name.trim().to_string()
    }
}

/// Six random digits, each value as likely as any other.
fn new_code() -> Option<[u8; 6]> {
    loop {
        let b = random_bytes(4)?;
        let v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if v < 4_294_000_000 {
            let mut code = *b"000000";
            let mut n = v % 1_000_000;
            for d in code.iter_mut().rev() {
                *d = b'0' + (n % 10) as u8;
                n /= 10;
            }
            return Some(code);
        }
    }
}

/// The card ends: its code is forgotten, and so is any ask.
fn card_end(s: &mut State) {
    s.card = Card::default();
}

/// The card as it stands at `now`, ending it when its time is up (the bool: it ended just now, so
/// discovery's pairing window closes).
fn card_view(s: &mut State, now: u32) -> (PairCard, bool) {
    let ended = PairCard { phase: PairPhase::Ended, peer_name: None, ends_at: 0 };
    if let Some(until) = s.locked_until {
        if until.wrapping_sub(now) as i32 > 0 {
            return (PairCard { phase: PairPhase::Locked { until }, peer_name: None, ends_at: until }, false);
        }
        s.locked_until = None;
    }
    if !s.card.open {
        return (ended, false);
    }
    if now.wrapping_sub(s.card.opened_at) >= CARD_MS {
        card_end(s);
        return (ended, true);
    }
    let peer_name = s.card.asked.as_ref().map(|a| a.client_name.clone());
    let phase = match (&s.card.paired, &s.card.asked) {
        (Some(name), _) => PairPhase::Paired { name: name.clone() },
        (None, Some(_)) => PairPhase::Code { code: s.card.code },
        (None, None) => PairPhase::Waiting,
    };
    (PairCard { phase, peer_name, ends_at: s.card.opened_at.wrapping_add(CARD_MS) }, false)
}

/// Opens the pairing card (the Kindle's own "pair a computer"): a fresh code for this card, kept until it
/// ends, and discovery announces this device while it is open. Napture's `begin` is refused unless a card is
/// open. While pairing is locked (five wrong codes) the card does not open: the answer says Locked.
pub fn pair_card_open(now: u32) -> PairCard {
    ensure_loaded();
    let locked = with_state(|s| matches!(card_view(s, now).0.phase, PairPhase::Locked { .. }));
    if !locked {
        let Some(code) = new_code() else {
            qlog!("link: no randomness for a pairing code");
            return pair_card_state(now);
        };
        with_state(|s| s.card = Card { open: true, code, opened_at: now, ..Card::default() });
        crate::linkfind::pairing_window(true);
        qlog!("link: the pairing card is open");
    }
    pair_card_state(now)
}

/// The pairing card as it stands (for the card's drawing; it ends itself when its time is up).
pub fn pair_card_state(now: u32) -> PairCard {
    let (card, ended) = with_state(|s| card_view(s, now));
    if ended {
        crate::linkfind::pairing_window(false);
        qlog!("link: the pairing card timed out");
    }
    card
}

/// Closes the pairing card: its code and any ask are forgotten. A lock stays until its time.
pub fn pair_card_close() {
    with_state(card_end);
    crate::linkfind::pairing_window(false);
}

/// A computer asks to pair (`POST /link/pair/begin`): taken only while the card is open and its computer has not
/// paired yet. The newest ask is the one the code finishes; the code stays the card's. Returns the session the
/// computer finishes with.
pub fn pair_begin(client_id: &str, client_name: &str, client_pub_b64: &str) -> Result<String, PairRefused> {
    pair_begin_at(client_id, client_name, client_pub_b64, now_ms())
}

fn pair_begin_at(client_id: &str, client_name: &str, client_pub_b64: &str, now: u32) -> Result<String, PairRefused> {
    ensure_loaded();
    if client_id.len() < 16 || client_id.len() > 64 || !client_id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(PairRefused::Wrong);
    }
    let client_pub = unbase64(client_pub_b64).and_then(|der| spki_unwrap(&der)).ok_or(PairRefused::Wrong)?;
    let session = hex(&random_bytes(16).ok_or(PairRefused::Wrong)?);
    let client_name = shown_name(client_name);
    with_state(|s| {
        match card_view(s, now).0.phase {
            PairPhase::Locked { .. } => return Err(PairRefused::Locked),
            PairPhase::Waiting | PairPhase::Code { .. } => {}
            PairPhase::Paired { .. } | PairPhase::Ended => return Err(PairRefused::NoCard),
        }
        s.card.asked = Some(Asked { session: session.clone(), client_id: client_id.to_string(), client_name, client_pub });
        Ok(())
    })?;
    qlog!("link: a computer asked to pair (the code is on the card)");
    Ok(session)
}

/// Finishes a pairing (`POST /link/pair/finish`): the card's code, compared in constant time, proves the
/// exchange, and the derived key is kept for good. A wrong code, or the right session with another computer's id
/// or key, is a miss; the fifth ends the card and locks pairing for PAIR_LOCK_MS. Returns (this device's id, its
/// name, its public key base64, the proof the computer checks).
pub fn pair_finish(session: &str, code: &str, client_id: &str, client_pub_b64: &str) -> Result<(String, String, String, String), PairRefused> {
    pair_finish_at(session, code, client_id, client_pub_b64, now_ms())
}

fn pair_finish_at(session: &str, code: &str, client_id: &str, client_pub_b64: &str, now: u32) -> Result<(String, String, String, String), PairRefused> {
    ensure_loaded();
    let client_key = unbase64(client_pub_b64).and_then(|der| spki_unwrap(&der));
    let (id, name, public) = with_state(|s| (s.id.clone(), s.name.clone(), s.public));
    let public = public.ok_or(PairRefused::Wrong)?;
    let public_b64 = base64(&spki_wrap(&public));
    let code = code.trim().as_bytes();
    let mut locked = false;
    let done = with_state(|s| {
        match card_view(s, now).0.phase {
            PairPhase::Locked { .. } => return Err(PairRefused::Locked),
            PairPhase::Code { .. } => {}
            _ => return Err(PairRefused::NoCard),
        }
        let asked = s.card.asked.as_ref().ok_or(PairRefused::NoCard)?;
        // (another session is no guess at this card's code: it is no ask this card has)
        if !same_bytes(asked.session.as_bytes(), session.as_bytes()) {
            return Err(PairRefused::Wrong);
        }
        let right = same_bytes(code, &s.card.code) && asked.client_id == client_id && client_key == Some(asked.client_pub);
        if !right {
            s.card.misses += 1;
            if s.card.misses >= CARD_MISSES {
                card_end(s);
                s.locked_until = Some(now.wrapping_add(PAIR_LOCK_MS));
                locked = true;
            }
            return Err(PairRefused::Wrong);
        }
        let mut shared = x25519_shared(&s.secret, &asked.client_pub).ok_or(PairRefused::Wrong)?;
        // (the salt holds the code, and the shared secret and the key are as good as the link: each zeroed after)
        let mut salt = [session.as_bytes(), b":", code].concat();
        let mut key = hkdf_sha256(&shared, &salt, b"grimoire-link-v1");
        zero(&mut salt);
        zero(&mut shared);
        let proof = hmac_hex(&key, &[b"grimoire-pair-v1:", session.as_bytes()]);
        let peer_name = asked.client_name.clone();
        let peer = Peer {
            id: client_id.to_string(),
            name: peer_name.clone(),
            pubkey: asked.client_pub,
            key,
            paired_at: now_s(),
            last_seen: 0,
        };
        zero(&mut key);
        // (a computer pairing again takes its own place: the one it replaces is kept aside, never copied, for a
        // save that fails)
        let replaced = match s.peers.iter().position(|p| p.id == peer.id) {
            Some(i) => Some((i, std::mem::replace(&mut s.peers[i], peer))),
            None => {
                peers_push(&mut s.peers, peer);
                None
            }
        };
        if !save_locked(s) {
            // (a pairing that would be gone after a restart is no pairing: the computer is told no)
            match replaced {
                Some((i, old)) => s.peers[i] = old,
                None => peers_retain(&mut s.peers, |p| p.id != client_id),
            }
            scrub_stack();
            return Err(PairRefused::NoCard);
        }
        drop(replaced);
        s.card.paired = Some(peer_name);
        s.card.asked = None;
        zero(&mut s.card.code);
        scrub_stack();
        Ok(proof)
    });
    match done {
        Ok(proof) => {
            crate::linkfind::pairing_window(false);
            qlog!("link: a computer paired");
            Ok((id, name, public_b64, proof))
        }
        Err(why) => {
            if locked {
                crate::linkfind::pairing_window(false);
                qlog!("link: five wrong codes: pairing is locked for %d s and the card ends", (PAIR_LOCK_MS / 1000) as i32);
                return Err(PairRefused::Locked);
            }
            Err(why)
        }
    }
}

// --- The paired computers: the Kindle's list, and Forget ---------------------

/// A paired computer's id: its X25519 key's fingerprint, hex, as it gave it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerId(pub String);

/// A paired computer, as the Kindle's list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerInfo {
    pub id: PeerId,
    /// its name as it gave it when it paired (control and bidi characters removed)
    pub name: String,
    /// when it paired, seconds since 1970
    pub paired_at: i64,
    /// when it last made a signed request, seconds since 1970 (kept to the hour across restarts); 0 for never
    pub last_seen: i64,
}

/// The paired computers, in the order they paired.
pub fn peers() -> Vec<PeerInfo> {
    ensure_loaded();
    with_state(|s| {
        s.peers
            .iter()
            .map(|p| PeerInfo { id: PeerId(p.id.clone()), name: p.name.clone(), paired_at: p.paired_at, last_seen: p.last_seen })
            .collect()
    })
}

/// Forgets a paired computer (the Kindle's Forget, or its own `POST /link/unlink`): its key goes from the file
/// and from memory, and so does what it had under way here. True when it was paired.
pub fn forget(id: &PeerId) -> bool {
    ensure_loaded();
    let gone = with_state(|s| {
        let before = s.peers.len();
        peers_retain(&mut s.peers, |p| p.id != id.0);
        let gone = s.peers.len() != before;
        if gone {
            save_locked(s);
        }
        gone
    });
    if gone {
        forgotten(Some(id));
        qlog!("link: a computer was forgotten");
    }
    gone
}

/// Forgets every paired computer. True when there was one.
pub fn forget_all() -> bool {
    ensure_loaded();
    let any = with_state(|s| {
        let any = !s.peers.is_empty();
        s.peers.clear();
        zero_spare(&mut s.peers);
        if any {
            save_locked(s);
        }
        any
    });
    if any {
        forgotten(None);
        qlog!("link: every computer was forgotten");
    }
    any
}

/// What a forgotten computer (None: every one) had under way here ends with it.
fn forgotten(id: Option<&PeerId>) {
    let id = id.map(|i| i.0.as_str());
    crate::linkfind::peer_forgotten(id);
    watch_drop(id);
    crate::httpd::link_forgotten(id);
}

/// A paired computer's name, by its id.
pub(crate) fn peer_name(id: &str) -> Option<String> {
    with_state(|s| s.peers.iter().find(|p| p.id == id).map(|p| p.name.clone()))
}

// --- A PDF a paired computer sent: the Kindle's yes --------------------------

/// A PDF a paired computer sent that is in and waits for the Kindle's yes (`push_answer`). It is held outside
/// import/ until then, removed after 3 minutes with no answer (or when the link goes off or its computer is
/// forgotten), and keeps the Kindle awake while it waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushOffer {
    /// the file's name as it will be kept (upload::upload_name: never a path)
    pub name: String,
    /// its size, bytes
    pub size: u64,
    /// the computer that sent it
    pub peer_name: String,
    /// this question's own number (question_serial): a sheet shows it, and its answer goes to it and no other, however
    /// alike the next one looks
    pub serial: u32,
}

static QUESTION_SERIAL: AtomicU32 = AtomicU32::new(0);

/// A new question's number (a PDF that waits, an ask to watch): never 0, never one given before in this run.
pub(crate) fn question_serial() -> u32 {
    loop {
        let n = QUESTION_SERIAL.fetch_add(1, SeqCst).wrapping_add(1);
        if n != 0 {
            return n;
        }
    }
}

/// The PDF that waits for the Kindle's yes, if one does.
pub fn push_pending() -> Option<PushOffer> {
    crate::httpd::link_held_offer().map(|(name, size, peer_name, serial)| PushOffer { name, size, peer_name, serial })
}

/// The Kindle's answer to the PDF that waits, as the sheet numbered `serial` showed it: yes imports it, no removes
/// it. One that is no longer that PDF (it went, and another came) is not answered.
pub fn push_answer(serial: u32, accept: bool) {
    #[cfg(feature = "sim")]
    if push_pending().is_some_and(|o| o.serial == serial) {
        sim_answered(if accept { "pdf yes" } else { "pdf no" });
    }
    crate::httpd::link_held_answer(serial, accept);
}

/// A computer unlinks itself (`POST /link/unlink`, signed).
pub fn unlink(peer_id: &str) {
    forget(&PeerId(peer_id.to_string()));
}

/// The answer a computer checks before trusting a newly discovered address: only a host with the
/// pairing key can produce it, so a spoofed announcement cannot draw signed requests elsewhere.
pub fn host_proof(peer_id: &str, challenge: &str) -> Option<String> {
    ensure_loaded();
    if challenge.is_empty()
        || challenge.len() > 64
        || !challenge.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    with_state(|s| {
        let peer = s.peers.iter().find(|p| p.id == peer_id)?;
        Some(hmac_hex(&peer.key, &[b"grimoire-host-v1:", challenge.as_bytes()]))
    })
}

/// Whether any computer is paired (for the settings row's summary, if it wants one).
pub fn paired_count() -> usize {
    ensure_loaded();
    with_state(|s| s.peers.len())
}

// --- Signed requests --------------------------------------------------------

/// A computer's signed request checked out: it was seen now (`last_seen`), written to the key file at most once an
/// hour while it keeps asking.
fn seen_now(peer_id: &str, now: i64) {
    with_state(|s| {
        let Some(p) = s.peers.iter_mut().find(|p| p.id == peer_id) else { return };
        let stale = now - p.last_seen >= 3600;
        p.last_seen = now;
        if stale {
            save_locked(s);
        }
    });
}

/// Checks a request's signature. `path` is the request target exactly as it arrived (query
/// included), which is what the computer signs. The nonce is remembered, so a replay is refused.
pub fn verify_signature(
    peer_id: &str,
    method: &[u8],
    path: &[u8],
    timestamp: &[u8],
    nonce: &[u8],
    body: &[u8],
    signature: &[u8],
) -> bool {
    let hash = hex(&crate::sha256::sha256(body));
    verify_signature_hash(peer_id, method, path, timestamp, nonce, hash.as_bytes(), signature)
}

/// The same check when the body's SHA-256 is already known (hex), as for an upload streamed to
/// disk: the signature covers that hash, and the bytes are compared against it once they are in.
pub fn verify_signature_hash(
    peer_id: &str,
    method: &[u8],
    path: &[u8],
    timestamp: &[u8],
    nonce: &[u8],
    body_hash_hex: &[u8],
    signature: &[u8],
) -> bool {
    ensure_loaded();
    let Ok(timestamp) = std::str::from_utf8(timestamp).unwrap_or("").parse::<i64>() else {
        return false;
    };
    // (the time is the computer's, read before any check: a distance that cannot overflow, whatever it says)
    if now_s().abs_diff(timestamp) > CLOCK_SKEW_S as u64 {
        return false;
    }
    if nonce.len() < 8 || nonce.len() > 128 {
        return false;
    }
    let nonce = String::from_utf8_lossy(nonce).into_owned();
    let expected = with_state(|s| {
        let peer = s.peers.iter().find(|p| p.id == peer_id)?;
        Some(hmac_hex(
            &peer.key,
            &[
                method,
                b"\n",
                path,
                b"\n",
                timestamp.to_string().as_bytes(),
                b"\n",
                nonce.as_bytes(),
                b"\n",
                body_hash_hex,
            ],
        ))
    });
    let Some(expected) = expected else { return false };
    if !same_bytes(expected.as_bytes(), signature) {
        return false;
    }
    let fresh = with_state(|s| nonce_fresh(s, peer_id, nonce.as_bytes(), timestamp, now_s()));
    if fresh {
        seen_now(peer_id, now_s());
    }
    fresh
}

/// A computer's tag in the replay list: the first 8 bytes of its id's SHA-256.
fn peer_tag(peer_id: &str) -> [u8; 8] {
    let full = crate::sha256::sha256(peer_id.as_bytes());
    let mut tag = [0u8; 8];
    tag.copy_from_slice(&full[..8]);
    tag
}

/// Whether a signed request's nonce is new (and now remembered): not one of the window's, and the request not signed
/// at or before its computer's floor (`seen_floors`). `ts` is the time it was signed, `now` the device's.
fn nonce_fresh(s: &mut State, peer_id: &str, nonce: &[u8], ts: i64, now: i64) -> bool {
    let tag = peer_tag(peer_id);
    // (a time out of the window is refused by the clock check before this: its nonce need not be kept, nor a floor
    // that only such a time could be at or before)
    s.seen.retain(|&(_, t, _)| now.abs_diff(t) <= CLOCK_SKEW_S as u64);
    s.seen_floors.retain(|&(_, f)| now.abs_diff(f) <= CLOCK_SKEW_S as u64);
    if s.seen_floors.iter().any(|&(t, f)| t == tag && ts <= f) {
        return false;
    }
    let full = crate::sha256::sha256(&[peer_id.as_bytes(), b"\0", nonce].concat());
    let mut digest = [0u8; 16];
    digest.copy_from_slice(&full[..16]);
    if s.seen.iter().any(|(d, _, _)| *d == digest) {
        return false;
    }
    if s.seen.len() >= SEEN_MAX {
        // (the computer that holds the most nonces gives up its oldest: a flood raises its own floor only)
        let mut counts: Vec<([u8; 8], usize)> = Vec::new();
        for &(_, _, t) in &s.seen {
            match counts.iter_mut().find(|(c, _)| *c == t) {
                Some((_, n)) => *n += 1,
                None => counts.push((t, 1)),
            }
        }
        let heaviest = counts.iter().max_by_key(|(_, n)| *n).map(|(t, _)| *t);
        if let Some((i, &(_, oldest, t))) = s.seen.iter().enumerate().filter(|(_, e)| Some(e.2) == heaviest).min_by_key(|(_, e)| e.1) {
            s.seen.swap_remove(i);
            match s.seen_floors.iter_mut().find(|(f, _)| *f == t) {
                Some((_, floor)) => *floor = (*floor).max(oldest),
                None => s.seen_floors.push((t, oldest)),
            }
        }
    }
    s.seen.push((digest, ts, tag));
    true
}

// --- Live view, for a paired computer ---------------------------------------

/// How long a computer's ask to watch stays on the Kindle with no answer: Napture asks again every 0.4 s for 20 s
/// from its first try, then gives up, so the question goes then too (its tries do not keep it up). An answer is
/// kept as long again for the computer's next try to take.
const LIVE_ASK_MS: u32 = 20_000;

/// A paired computer asked to watch the Kindle's screen: the Kindle asks its user each time a computer starts
/// watching (`live_answer`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveAsk {
    /// the computer that asked
    pub peer_name: String,
    /// this ask's own number (question_serial), as PushOffer's
    pub serial: u32,
}

/// An ask to watch, with its answer once there is one (taken by the computer's next try).
struct WatchAsk {
    peer_id: String,
    peer_name: String,
    /// when the computer first asked, or when the Kindle answered (ms): the ask goes LIVE_ASK_MS after
    since: u32,
    answer: Option<bool>,
    serial: u32,
}

/// Where a computer's ask to watch stands (linkhttp's /link/live/page).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveGate {
    /// on the Kindle, or another computer's ask is: the computer tries again in a moment
    Asking,
    /// the Kindle said yes: the computer gets its session once the streams are on
    Allowed,
    /// the Kindle said no
    Denied,
}

/// A paired computer asks to watch (each try): its ask is put on the Kindle, or the answer it had is taken. A no
/// is taken once; a yes is spent when the computer's session is opened (`live_admitted`).
pub(crate) fn live_request(peer_id: &str, now: u32) -> LiveGate {
    with_state(|s| {
        if s.watch.as_ref().is_some_and(|q| now.wrapping_sub(q.since) as i32 > LIVE_ASK_MS as i32) {
            s.watch = None;
        }
        let gate = match &mut s.watch {
            Some(q) if q.peer_id == peer_id => {
                match q.answer {
                    Some(true) => LiveGate::Allowed,
                    Some(false) => LiveGate::Denied,
                    None => LiveGate::Asking,
                }
            }
            Some(_) => LiveGate::Asking,
            None => {
                let peer_name = s.peers.iter().find(|p| p.id == peer_id).map(|p| p.name.clone()).unwrap_or_default();
                s.watch = Some(WatchAsk { peer_id: peer_id.to_string(), peer_name, since: now, answer: None, serial: question_serial() });
                LiveGate::Asking
            }
        };
        if gate == LiveGate::Denied {
            s.watch = None;
        }
        gate
    })
}

/// The computer's session is open: its yes is spent, and the next time it starts watching the Kindle asks again.
pub(crate) fn live_admitted(peer_id: &str) {
    watch_drop(Some(peer_id));
}

/// The ask goes unanswered: `peer`'s (None: whoever's), as when the link goes off or its computer is forgotten.
pub(crate) fn watch_drop(peer: Option<&str>) {
    with_state(|s| {
        if s.watch.as_ref().is_some_and(|q| peer.is_none_or(|p| p == q.peer_id)) {
            s.watch = None;
        }
    });
}

/// A paired computer that asks to watch the Kindle's screen and waits for the Kindle's answer, if one does.
pub fn live_pending() -> Option<LiveAsk> {
    live_pending_at(now_ms())
}

pub(crate) fn live_pending_at(now: u32) -> Option<LiveAsk> {
    with_state(|s| {
        s.watch
            .as_ref()
            .filter(|q| q.answer.is_none() && now.wrapping_sub(q.since) as i32 <= LIVE_ASK_MS as i32)
            .map(|q| LiveAsk { peer_name: q.peer_name.clone(), serial: q.serial })
    })
}

/// The Kindle's answer to the computer that asks to watch: yes turns the streams on (unless Share's Live view
/// has them on already) and the computer's next try gets its session; no refuses it.
pub fn live_answer(serial: u32, allow: bool) {
    let now = now_ms();
    #[cfg(feature = "sim")]
    if live_pending_at(now).is_some_and(|q| q.serial == serial) {
        sim_answered(if allow { "live yes" } else { "live no" });
    }
    let yes = with_state(|s| match &mut s.watch {
        Some(q) if q.serial == serial && q.answer.is_none() && now.wrapping_sub(q.since) as i32 <= LIVE_ASK_MS as i32 => {
            q.answer = Some(allow);
            q.since = now;
            allow
        }
        _ => false,
    });
    if yes {
        live_ask();
    }
}

/// Live view asked for by the computer: 0 none, 1 asked (the app starts it next tick), 2 running,
/// 3 the computer closed it (the app turns it off next tick). The streams are the Share screen's
/// Live view, so nothing about the picture differs: this is only who may watch it, and with no card
/// or code here.
static LIVE_LINK: AtomicU32 = AtomicU32::new(0);
/// When a viewer was last seen (ms), for the stop after nobody has watched for a while.
static LIVE_SEEN_MS: AtomicU32 = AtomicU32::new(0);
/// How long the streams stay on with no browser connected (a closed tab, a laptop asleep).
const LIVE_NONE_MS: u32 = 8_000;

/// The computer asked for Live view (the route's 503 says to try again in a moment). The ask is
/// taken even from 2 when the streams stopped under them (Live view ends itself, the Kindle
/// slept), and the next tick starts them again; while they run it changes nothing.
pub fn live_ask() {
    if LIVE_LINK.load(SeqCst) == 2 && crate::live::live_on() {
        return;
    }
    LIVE_LINK.store(1, SeqCst);
}

/// Whether the app should turn the streams on now. Not when they are on already: then they are
/// Share's Live view's, which the link watches but never stops.
pub fn live_asked() -> bool {
    if LIVE_LINK.load(SeqCst) != 1 {
        return false;
    }
    if crate::live::live_on() {
        LIVE_LINK.store(0, SeqCst);
        return false;
    }
    true
}

/// Share's screen opened Live view itself (its card, for a phone): from now on the streams are
/// Share's, and the link no longer stops them, even if it turned them on.
pub fn live_shared() {
    LIVE_LINK.store(0, SeqCst);
}

/// The streams are on for the computer; forget the ask. `now` is the tick's own reading (the one
/// `live_idle` is asked with): starting the streams takes a while, and now_ms() here would be later
/// than this tick's now, which the wait below reads as wrapped round to a very long time.
pub fn live_began(now: u32) {
    LIVE_LINK.store(2, SeqCst);
    LIVE_SEEN_MS.store(now, SeqCst);
}

pub fn live_running() -> bool {
    LIVE_LINK.load(SeqCst) == 2
}

/// A viewer is connected (the app sees them each tick): live view stays on.
pub fn live_seen(now: u32) {
    if LIVE_LINK.load(SeqCst) == 2 {
        LIVE_SEEN_MS.store(now, SeqCst);
    }
}

/// Nobody has watched for a while: the streams can go. Signed, as live_poll's wait is: a reading
/// taken before the last viewer's (a tick's now is older than what its httpd poll just stored) is
/// no wait at all, not 49 days of it.
pub fn live_idle(now: u32) -> bool {
    LIVE_LINK.load(SeqCst) == 2
        && now.wrapping_sub(LIVE_SEEN_MS.load(SeqCst)) as i32 > LIVE_NONE_MS as i32
}

/// The computer let go of Live view (`POST /link/live/stop`): the streams go at the next tick,
/// rather than when the wait for a viewer runs out (a closed tab the Kindle cannot see go).
pub fn live_hang_up() {
    // (only streams the link turned on: Share's Live view is never stopped from here)
    if LIVE_LINK.compare_exchange(2, 3, SeqCst, SeqCst).is_err() {
        let _ = LIVE_LINK.compare_exchange(1, 0, SeqCst, SeqCst);
    }
}

/// Whether a paired computer has closed its Live view.
pub fn live_hung_up() -> bool {
    LIVE_LINK.load(SeqCst) == 3
}

/// The streams are off again (or could not start): the next ask starts them afresh.
pub fn live_forgotten() {
    LIVE_LINK.store(0, SeqCst);
}

// --- Discovery's datagrams (linkfind.rs sends them) -------------------------

/// The announcement linkfind.rs broadcasts and answers a probe with: this Kindle's id, name, server
/// port and public key.
pub(crate) fn announcement(port: i32) -> Option<String> {
    ensure_loaded();
    let (id, name, public) = with_state(|s| (s.id.clone(), s.name.clone(), s.public));
    let public = public?;
    let name = name.replace('"', "'");
    Some(format!(
        "{}{{\"v\":{},\"id\":\"{}\",\"name\":\"{}\",\"port\":{},\"pub\":\"{}\"}}",
        ANNOUNCEMENT_PREFIX,
        PROTOCOL_VERSION,
        id,
        name,
        port,
        base64(&spki_wrap(&public))
    ))
}

/// Turns the link on (the server owner is httpd's job) and keeps discovery (linkfind.rs) running while awake.
pub fn set_enabled(on: bool, port: i32) {
    if on {
        ensure_loaded();
    }
    crate::linkfind::set_enabled(on, port);
}

static EVENT_SERIAL: AtomicU32 = AtomicU32::new(0);

/// One change event for every paired computer, each signed with that computer's link key, with that computer's id
/// (linkfind sends each to its own computer's address only): the event's name is public, but only the Kindle that
/// holds a pairing key can ask its shelf to look again. None (and no serial used up) when no computer is paired.
pub(crate) fn library_event_messages() -> Vec<(String, String)> {
    with_state(|s| {
        if s.peers.is_empty() {
            return Vec::new();
        }
        let serial = EVENT_SERIAL.fetch_add(1, SeqCst).wrapping_add(1);
        let signed = format!("grimoire-event-v1:{}:{}:{}", s.id, s.event_boot, serial);
        s.peers
            .iter()
            .map(|peer| {
                let sig = hmac_hex(&peer.key, &[signed.as_bytes()]);
                let text = format!(
                    "{}{{\"v\":{},\"id\":\"{}\",\"boot\":\"{}\",\"serial\":{},\"sig\":\"{}\"}}",
                    EVENT_PREFIX, PROTOCOL_VERSION, s.id, s.event_boot, serial, sig
                );
                (peer.id.clone(), text)
            })
            .collect::<Vec<(String, String)>>()
    })
}

/// For httpd.rs's tests: a device with its keys and nothing read from disk (the card closed, no lock), and a
/// computer's id and public key (base64 SPKI) as Napture sends them.
#[cfg(test)]
pub(crate) fn test_device() {
    with_state(|s| {
        s.loaded = true;
        s.secret = [0x42u8; 32];
        s.public = x25519_public(&s.secret);
        s.id = "abababababababab".to_string();
        s.card = Card::default();
        s.locked_until = None;
    });
}

#[cfg(test)]
pub(crate) fn test_computer(n: u8) -> (String, String) {
    let public = x25519_public(&[n; 32]).expect("key");
    (format!("{n:02x}").repeat(8), base64(&spki_wrap(&public)))
}

/// For httpd.rs's tests: computer `id` paired with link key `key`, and the signature its request would carry.
#[cfg(test)]
pub(crate) fn test_pair(id: &str, key: [u8; 32]) {
    with_state(|s| {
        peers_retain(&mut s.peers, |p| p.id != id);
        peers_push(&mut s.peers, Peer { id: id.to_string(), name: "Test".to_string(), pubkey: [1u8; 32], key, paired_at: 0, last_seen: 0 });
    });
}

/// For the tests: an allocator that, while armed, reads every block the program frees or moves (a realloc frees the
/// old place) for a few byte patterns (a link key, its HMAC pads, the device secret, their hex) and counts the
/// blocks that held one: a heap scan at the moment memory is given back, which is the memory a child forked later
/// inherits. Disarmed it only passes each call on.
#[cfg(test)]
pub(crate) mod freed_watch {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::UnsafeCell;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

    pub const PATTERN: usize = 16;
    const PATTERNS: usize = 16;
    struct Patterns(UnsafeCell<[[u8; PATTERN]; PATTERNS]>);
    // SAFETY: written only while disarmed, by the one test that arms it; read only while armed.
    unsafe impl Sync for Patterns {}
    static SET: Patterns = Patterns(UnsafeCell::new([[0; PATTERN]; PATTERNS]));
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    static ARMED: AtomicBool = AtomicBool::new(false);
    static HITS: AtomicUsize = AtomicUsize::new(0);

    pub struct Watch;
    #[global_allocator]
    static ALLOCATOR: Watch = Watch;

    /// Whether the n bytes at p hold a pattern (read byte by byte, as raw memory: no allocation here).
    fn scan(p: *const u8, n: usize) {
        if !ARMED.load(SeqCst) || n < PATTERN {
            return;
        }
        // SAFETY: SET is not written while armed.
        let set = unsafe { &*SET.0.get() };
        let count = COUNT.load(SeqCst);
        for at in 0..=n - PATTERN {
            for pat in &set[..count] {
                // SAFETY: at + i < n: within the block of n bytes being freed, still allocated here.
                if (0..PATTERN).all(|i| unsafe { std::ptr::read_volatile(p.add(at + i)) } == pat[i]) {
                    HITS.fetch_add(1, SeqCst);
                    return;
                }
            }
        }
    }

    // SAFETY: every call is System's with the same arguments; scan only reads the block before it goes.
    unsafe impl GlobalAlloc for Watch {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            unsafe { System.alloc(l) }
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            unsafe { System.alloc_zeroed(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            scan(p, l.size());
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
            scan(p, l.size());
            unsafe { System.realloc(p, l, new) }
        }
    }

    /// Watches for these patterns from now on.
    pub fn arm(patterns: &[[u8; PATTERN]]) {
        ARMED.store(false, SeqCst);
        assert!(patterns.len() <= PATTERNS);
        // SAFETY: disarmed: nothing reads SET meanwhile.
        let set = unsafe { &mut *SET.0.get() };
        set[..patterns.len()].copy_from_slice(patterns);
        COUNT.store(patterns.len(), SeqCst);
        HITS.store(0, SeqCst);
        ARMED.store(true, SeqCst);
    }

    /// Stops watching: the number of blocks freed or moved meanwhile that held a pattern.
    pub fn disarm() -> usize {
        ARMED.store(false, SeqCst);
        HITS.load(SeqCst)
    }
}

#[cfg(test)]
pub(crate) fn test_sign(key: &[u8; 32], method: &str, path: &str, ts: i64, nonce: &str, body_hash_hex: &str) -> String {
    hmac_hex(key, &[method.as_bytes(), b"\n", path.as_bytes(), b"\n", ts.to_string().as_bytes(), b"\n", nonce.as_bytes(), b"\n", body_hash_hex.as_bytes()])
}

#[cfg(test)]
pub(crate) fn test_now_s() -> i64 {
    now_s()
}

/// For linkfind.rs's test: the computers paired, one per link key (none clears them).
#[cfg(test)]
pub(crate) fn test_pair_for_events(keys: &[[u8; 32]]) {
    with_state(|s| {
        s.id = "abababababababab".to_string();
        s.peers = keys
            .iter()
            .enumerate()
            .map(|(i, key)| Peer { id: format!("{i:016x}"), name: format!("Test {i}"), pubkey: [1u8; 32], key: *key, paired_at: 0, last_seen: 0 })
            .collect();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        let bytes: Vec<u8> = (0..40u8).collect();
        assert_eq!(unbase64(&base64(&bytes)).unwrap(), bytes);
        assert_eq!(base64(b"a"), "YQ==");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");
    }

    /// A scratch folder of this test's own (under GRIMOIRE_TEST_TMP when the Makefile sets it).
    fn scratch(name: &str) -> std::path::PathBuf {
        let base = std::env::var("GRIMOIRE_TEST_TMP").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let dir = base.join(format!("link-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    /// The state as a fresh run has it: nothing read yet.
    fn state_fresh() {
        with_state(|s| {
            s.loaded = false;
            s.secret = [0u8; 32];
            s.public = None;
            s.id.clear();
            s.peers.clear();
        });
    }

    /// The keys live in Grimoire's own folder (GRIMOIRE_STATE here, /var/local/grimoire on the Kindle), 0600 in a
    /// 0700 folder, never in the data root; a key file a build before 2.4 left in the data root is wiped, and what
    /// it held is not taken. A second run reads the same device key and computers back.
    #[test]
    fn the_keys_live_in_grimoires_own_folder_and_the_storage_copy_is_wiped() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("keys");
        let (root, state) = (dir.join("root"), dir.join("state"));
        std::fs::create_dir_all(root.join(".link")).expect("root");
        let old = format!("# Grimoire link (Napture). The secret never leaves this Kindle.\ndevice {} {} Kindle\npeer {} {} {} Intruder\n", "ab".repeat(8), "11".repeat(32), "cd".repeat(8), "22".repeat(32), base64(&spki_wrap(&[3u8; 32])));
        std::fs::write(root.join(".link/state"), old).expect("old keys");
        crate::store::store_init(root.to_str().expect("root"));
        let was = std::env::var_os("GRIMOIRE_STATE");
        std::env::set_var("GRIMOIRE_STATE", &state);
        state_fresh();
        ensure_loaded();
        assert!(!root.join(".link").exists(), "the copy in the storage is wiped, its folder too");
        let (id, secret, peers) = with_state(|s| (s.id.clone(), s.secret, s.peers.len()));
        assert_ne!(secret, [0x11u8; 32], "nothing of the old file is taken");
        assert_eq!(peers, 0);
        let tag = std::fs::read_dir(&state).expect("own folder").next().expect("a data root's folder").expect("entry").path();
        let file = tag.join("link").join(KEYS_FILE);
        assert_eq!(std::fs::metadata(tag.join("link")).expect("link folder").permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(&file).expect("key file").permissions().mode() & 0o777, 0o600);
        // a computer paired, then a second run
        with_state(|s| {
            peers_push(&mut s.peers, Peer { id: "ef".repeat(8), name: "lucbook".to_string(), pubkey: [4u8; 32], key: [5u8; 32], paired_at: 1_765_000_000, last_seen: 0 });
            assert!(save_locked(s));
        });
        state_fresh();
        ensure_loaded();
        let again = with_state(|s| (s.id.clone(), s.secret, s.peers.iter().map(|p| (p.id.clone(), p.name.clone(), p.key, p.paired_at)).collect::<Vec<_>>()));
        assert_eq!((again.0, again.1), (id, secret));
        assert_eq!(again.2, vec![("ef".repeat(8), "lucbook".to_string(), [5u8; 32], 1_765_000_000)]);
        match was {
            Some(v) => std::env::set_var("GRIMOIRE_STATE", v),
            None => std::env::remove_var("GRIMOIRE_STATE"),
        }
        state_fresh();
        with_state(|s| s.loaded = true); // (no other test reads or writes a key file)
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A device that has its keys (no file read), the data root a scratch folder for the key file.
    fn device_ready(name: &str) -> std::path::PathBuf {
        let dir = scratch(name);
        crate::store::store_init(dir.to_str().expect("root"));
        state_fresh();
        with_state(|s| {
            s.loaded = true;
            s.secret = [0x42u8; 32];
            s.public = x25519_public(&s.secret);
            s.id = "abababababababab".to_string();
            s.card = Card::default();
            s.locked_until = None;
        });
        dir
    }

    /// A computer's id and public key (base64 SPKI), as Napture sends them.
    fn computer(n: u8) -> (String, String) {
        let public = x25519_public(&[n; 32]).expect("key");
        (format!("{n:02x}").repeat(8), base64(&spki_wrap(&public)))
    }

    fn code_of(card: &PairCard) -> [u8; 6] {
        match card.phase {
            PairPhase::Code { code } => code,
            ref other => panic!("no code: {other:?}"),
        }
    }

    /// Pairing starts on the Kindle: no card, no ask. The card's code is made as it opens and stays the
    /// card's through every ask; the code that finishes it pairs the computer, which the card then names.
    #[test]
    fn pairing_needs_the_card_and_its_code_is_the_cards() {
        let dir = device_ready("card");
        let (id, public) = computer(7);
        assert_eq!(pair_begin_at(&id, "lucbook", &public, 1000), Err(PairRefused::NoCard));
        let card = pair_card_open(1000);
        assert_eq!((card.phase.clone(), card.ends_at), (PairPhase::Waiting, 1000 + CARD_MS));
        let first = pair_begin_at(&id, "luc\u{202e}book", &public, 2000).expect("an ask");
        let code = code_of(&pair_card_state(2000));
        assert_eq!(pair_card_state(2000).peer_name.as_deref(), Some("lucbook"), "no bidi control in a name");
        let session = pair_begin_at(&id, "lucbook", &public, 3000).expect("a second ask");
        assert_ne!(first, session);
        assert_eq!(code_of(&pair_card_state(3000)), code, "the code stays the card's");
        // the first ask's session is no longer the card's; a wrong code is a miss
        assert_eq!(pair_finish_at(&first, std::str::from_utf8(&code).unwrap(), &id, &public, 3500).map(|_| ()), Err(PairRefused::Wrong));
        let wrong = if code == *b"000000" { "000001" } else { "000000" };
        assert_eq!(pair_finish_at(&session, wrong, &id, &public, 4000).map(|_| ()), Err(PairRefused::Wrong));
        let (kid, _, _, proof) = pair_finish_at(&session, std::str::from_utf8(&code).unwrap(), &id, &public, 5000).expect("paired");
        assert_eq!(kid, "abababababababab");
        assert_eq!(proof.len(), 64);
        assert_eq!(pair_card_state(5000).phase, PairPhase::Paired { name: "lucbook".to_string() });
        assert_eq!(with_state(|s| s.peers.iter().map(|p| p.id.clone()).collect::<Vec<_>>()), vec![id.clone()]);
        assert_eq!(pair_begin_at(&id, "lucbook", &public, 6000), Err(PairRefused::NoCard), "the card is done");
        pair_card_close();
        assert_eq!(pair_card_state(7000).phase, PairPhase::Ended);
        // a card left open ends by itself
        pair_card_open(10_000);
        assert_eq!(pair_card_state(10_000 + CARD_MS).phase, PairPhase::Ended);
        assert_eq!(pair_begin_at(&id, "lucbook", &public, 10_000 + CARD_MS), Err(PairRefused::NoCard));
        state_fresh();
        with_state(|s| s.loaded = true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Share's rule: the fifth wrong code ends the card and locks pairing for 30 s, during which no card opens and
    /// no ask is taken; then a new card has a new code.
    #[test]
    fn five_wrong_codes_lock_pairing_and_end_the_card() {
        let dir = device_ready("lock");
        let (id, public) = computer(9);
        pair_card_open(0);
        let session = pair_begin_at(&id, "Napture", &public, 10).expect("an ask");
        let code = code_of(&pair_card_state(10));
        let wrong = if code == *b"000000" { "000001" } else { "000000" };
        for i in 0..4 {
            assert_eq!(pair_finish_at(&session, wrong, &id, &public, 20 + i).map(|_| ()), Err(PairRefused::Wrong));
        }
        // (the right code with another computer's key is a miss too)
        let (_, other) = computer(10);
        assert_eq!(pair_finish_at(&session, std::str::from_utf8(&code).unwrap(), &id, &other, 30).map(|_| ()), Err(PairRefused::Locked));
        assert_eq!(pair_card_state(40).phase, PairPhase::Locked { until: 30 + PAIR_LOCK_MS });
        assert_eq!(pair_finish_at(&session, std::str::from_utf8(&code).unwrap(), &id, &public, 50).map(|_| ()), Err(PairRefused::Locked));
        assert_eq!(pair_begin_at(&id, "Napture", &public, 60), Err(PairRefused::Locked));
        assert_eq!(pair_card_open(70).phase, PairPhase::Locked { until: 30 + PAIR_LOCK_MS }, "no card opens while locked");
        assert_eq!(pair_card_state(30 + PAIR_LOCK_MS).phase, PairPhase::Ended);
        assert_eq!(pair_card_open(30 + PAIR_LOCK_MS).phase, PairPhase::Waiting);
        assert!(with_state(|s| s.peers.is_empty()));
        pair_card_close();
        state_fresh();
        with_state(|s| s.loaded = true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The Kindle's list: who paired and when, and Forget for one or for all, each kept in the key file.
    #[test]
    fn the_list_of_paired_computers_and_forget() {
        let dir = device_ready("forget");
        with_state(|s| {
            for (n, name) in [(1u8, "lucbook"), (2, "desk")] {
                peers_push(&mut s.peers, Peer { id: format!("{n:02x}").repeat(8), name: name.to_string(), pubkey: [n; 32], key: [n; 32], paired_at: 100 * n as i64, last_seen: 0 });
            }
        });
        let list = peers();
        assert_eq!(list.iter().map(|p| (p.name.as_str(), p.paired_at, p.last_seen)).collect::<Vec<_>>(), vec![("lucbook", 100, 0), ("desk", 200, 0)]);
        seen_now(&list[1].id.0, 5000);
        assert_eq!(peers()[1].last_seen, 5000);
        assert!(forget(&list[0].id));
        assert!(!forget(&list[0].id), "forgotten already");
        assert_eq!(peers().len(), 1);
        let kept = String::from_utf8(keys_read().expect("key file")).expect("text");
        assert!(!kept.contains(&list[0].id.0) && kept.contains(&format!("{} 200 5000 desk", base64(&spki_wrap(&[2u8; 32])))), "{kept}");
        assert!(forget_all());
        assert!(!forget_all());
        assert!(peers().is_empty());
        state_fresh();
        with_state(|s| s.loaded = true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A nonce is refused while its time is in the window, however many requests come between: when the list is
    /// full the oldest goes, and nothing signed at or before its time is taken from then on.
    #[test]
    fn a_replay_is_refused_for_the_whole_window() {
        with_state(|s| {
            s.seen.clear();
            s.seen_floors.clear();
        });
        let now = 1_765_000_000;
        assert!(with_state(|s| nonce_fresh(s, "ab", b"first-nonce", now - 200, now)));
        assert!(!with_state(|s| nonce_fresh(s, "ab", b"first-nonce", now - 200, now)), "a replay");
        assert!(with_state(|s| nonce_fresh(s, "cd", b"first-nonce", now - 200, now)), "another computer's own nonce");
        // a busy shelf: the list turns over
        for i in 0..SEEN_MAX {
            assert!(with_state(|s| nonce_fresh(s, "ab", format!("busy-{i}").as_bytes(), now - 100 + (i / 64) as i64, now)));
        }
        assert!(with_state(|s| s.seen.len()) <= SEEN_MAX);
        assert!(!with_state(|s| nonce_fresh(s, "ab", b"first-nonce", now - 200, now)), "a nonce that left the list, its time still in the window");
        assert!(with_state(|s| nonce_fresh(s, "ab", b"next-nonce", now, now)), "a new request");
        // the window passes: what is out of it goes
        assert!(with_state(|s| nonce_fresh(s, "ab", b"later", now + 400, now + 400)));
        assert!(with_state(|s| s.seen.len()) < SEEN_MAX);
        with_state(|s| {
            s.seen.clear();
            s.seen_floors.clear();
        });
    }

    /// One computer's flood turns the list over without touching another's: the flooder gives up its own oldest
    /// nonces and its own floor rises, while the other's nonces stay refused as replays and its requests signed at
    /// any time in the window are still taken.
    #[test]
    fn one_computers_flood_raises_its_own_floor_only() {
        with_state(|s| {
            s.seen.clear();
            s.seen_floors.clear();
        });
        let now = 1_765_000_000;
        // B made a few requests a while ago
        for i in 0..8 {
            assert!(with_state(|s| nonce_fresh(s, "bb", format!("b-{i}").as_bytes(), now - 250, now)));
        }
        // A floods: twice the list, all signed later than B's
        for i in 0..2 * SEEN_MAX {
            assert!(with_state(|s| nonce_fresh(s, "aa", format!("flood-{i}").as_bytes(), now - 200 + (i / 64) as i64, now)));
        }
        assert!(with_state(|s| s.seen.len()) <= SEEN_MAX);
        // B's nonces are still in the list (refused as replays), and B's floor never rose
        for i in 0..8 {
            assert!(!with_state(|s| nonce_fresh(s, "bb", format!("b-{i}").as_bytes(), now - 250, now)), "B's replay {i}");
        }
        assert!(with_state(|s| nonce_fresh(s, "bb", b"b-new-old-time", now - 299, now)), "B signed early in the window");
        // A's own floor rose: A's request signed at its old times is refused, a new one taken
        assert!(!with_state(|s| nonce_fresh(s, "aa", b"a-new-old-time", now - 200, now)));
        assert!(with_state(|s| nonce_fresh(s, "aa", b"a-new", now, now)));
        with_state(|s| {
            s.seen.clear();
            s.seen_floors.clear();
        });
    }

    #[test]
    fn spki_wraps_and_unwraps() {
        let key = [7u8; 32];
        assert_eq!(spki_unwrap(&spki_wrap(&key)).unwrap(), key);
        assert!(spki_unwrap(&[0u8; 40]).is_none());
    }

    #[test]
    fn hmac_matches_the_rfc_vector() {
        // RFC 4231, test case 2.
        let mac = hmac(b"Jefe", &[b"what do ya want ", b"for nothing?"]);
        assert_eq!(hex(&mac), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn hkdf_matches_rfc5869_case_1() {
        let ikm = [0x0bu8; 22];
        let salt: Vec<u8> = (0..13u8).map(|i| i as u8).collect();
        let info: Vec<u8> = (0xf0..0xfau8).collect();
        let output = hkdf_sha256(&ikm, &salt, &info);
        assert_eq!(hex(&output), "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf");
    }

    #[test]
    fn both_sides_derive_the_same_link_key() {
        // The computer's side of the handshake (Napture: X25519 + HKDF-SHA256 + HMAC).
        let kindle_secret = [1u8; 32];
        let client_secret = [2u8; 32];
        let kindle_public = x25519_public(&kindle_secret).unwrap();
        let client_public = x25519_public(&client_secret).unwrap();

        let salt = b"session:123456";
        let kindle_key = hkdf_sha256(
            &x25519_shared(&kindle_secret, &client_public).unwrap(),
            salt,
            b"grimoire-link-v1",
        );
        let client_key = hkdf_sha256(
            &x25519_shared(&client_secret, &kindle_public).unwrap(),
            salt,
            b"grimoire-link-v1",
        );
        assert_eq!(kindle_key, client_key);
        assert_eq!(
            hmac_hex(&kindle_key, &[b"grimoire-pair-v1:", b"session"]),
            hmac_hex(&client_key, &[b"grimoire-pair-v1:", b"session"])
        );
    }

    /// The Kindle asks each time a computer starts watching: one ask however often it tries, which goes 20 s after
    /// its first try with no answer; a no refuses it once, a yes lets it in once.
    #[test]
    fn the_kindle_asks_before_a_computer_watches() {
        let (a, b) = ("aa".repeat(8), "bb".repeat(8));
        let dir = device_ready("watch");
        with_state(|s| {
            s.watch = None;
            peers_push(&mut s.peers, Peer { id: a.clone(), name: "Desk".to_string(), pubkey: [1; 32], key: [2; 32], paired_at: 0, last_seen: 0 });
        });
        live_forgotten();
        assert_eq!(live_request(&a, 1_000), LiveGate::Asking);
        assert_eq!(live_pending_at(1_000).map(|q| q.peer_name), Some("Desk".to_string()));
        assert_eq!(live_request(&b, 1_400), LiveGate::Asking, "another computer waits its turn");
        assert_eq!(live_pending_at(1_400).map(|q| q.peer_name), Some("Desk".to_string()));
        // its tries keep no ask up past 20 s from the first
        assert_eq!(live_request(&a, 1_000 + LIVE_ASK_MS), LiveGate::Asking);
        assert!(live_pending_at(1_000 + LIVE_ASK_MS).is_some());
        assert_eq!(live_pending_at(1_001 + LIVE_ASK_MS), None, "Napture gave up: no question left");
        assert_eq!(live_request(&a, 1_001 + LIVE_ASK_MS), LiveGate::Asking, "a new start, a new ask");
        // no: refused once, and the next start asks again
        with_state(|s| s.watch.as_mut().expect("ask").since = now_ms());
        live_answer(live_pending().expect("ask").serial, false);
        assert_eq!(live_pending(), None);
        assert!(!live_asked(), "no streams for a no");
        let now = now_ms();
        assert_eq!(live_request(&a, now), LiveGate::Denied);
        assert_eq!(live_request(&a, now), LiveGate::Asking, "asked again");
        // yes: the streams are asked for, the computer is let in once
        live_answer(live_pending().expect("ask").serial, true);
        assert!(live_asked());
        assert_eq!(live_request(&a, now + 400), LiveGate::Allowed);
        live_admitted(&a);
        assert_eq!(live_request(&a, now + 800), LiveGate::Asking, "the next start asks again");
        assert_eq!(live_request(&a, now + 10_000), LiveGate::Asking, "a try");
        // an answer to an ask that went goes to no other, however alike it looks: the same computer asks again
        let old = live_pending_at(now + 10_000).expect("ask");
        with_state(|s| s.watch = None);
        assert_eq!(live_request(&a, now_ms()), LiveGate::Asking);
        let new = live_pending().expect("asked again");
        assert!(old.peer_name == new.peer_name && old.serial != new.serial);
        live_answer(old.serial, true);
        assert!(live_pending() == Some(new.clone()) && live_request(&a, now_ms()) == LiveGate::Asking, "the old sheet's yes lets nobody in");
        with_state(|s| s.watch = None);
        assert_eq!(live_request(&a, now + 800), LiveGate::Asking);
        assert!(live_pending_at(now + 800 + LIVE_ASK_MS).is_some());
        assert_eq!(live_pending_at(now + 801 + LIVE_ASK_MS), None, "however often it tried");
        // its computer forgotten: gone
        let later = now + 801 + LIVE_ASK_MS;
        assert_eq!(live_request(&a, later), LiveGate::Asking, "a fresh ask");
        forget(&PeerId(a.clone()));
        assert_eq!(live_pending_at(later), None);
        live_forgotten();
        state_fresh();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// No copy of a link key or of the device secret is left in memory the program gives back (which a child forked
    /// later inherits): pairing, signed requests, a host proof, change events, a list that grows past its room, a
    /// Forget and the list freed whole are each watched by an allocator that reads every block freed or moved for
    /// the key, its HMAC pads, the secret and their hex (freed_watch).
    #[test]
    fn no_link_key_is_left_in_freed_memory() {
        let dir = device_ready("residue");
        // (a secret no other test value repeats: the patterns must match only a real copy)
        let secret: [u8; 32] = std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(11));
        with_state(|s| {
            s.secret = secret;
            s.public = x25519_public(&secret);
        });
        let more = |n: u8| Peer { id: format!("{n:02x}").repeat(8), name: "More".to_string(), pubkey: [n; 32], key: [n; 32], paired_at: 0, last_seen: 0 };
        // a computer paired before it: the one that pairs now comes second in the list
        with_state(|s| peers_push(&mut s.peers, more(0xee)));
        let (id, public_b64) = computer(9);
        let card = pair_card_open(1_000);
        let _ = card;
        let session = pair_begin_at(&id, "lucbook", &public_b64, 1_100).expect("begin");
        let code = code_of(&pair_card_state(1_200));
        // the link key the pairing will make, worked out here first, as Napture works it out
        let shared = x25519_shared(&secret, &x25519_public(&[9; 32]).expect("key")).expect("shared");
        let key = hkdf_sha256(&shared, &[session.as_bytes(), b":", &code].concat(), b"grimoire-link-v1");
        let window = |b: &[u8]| -> [u8; freed_watch::PATTERN] { b[..freed_watch::PATTERN].try_into().expect("16") };
        let pad = |x: u8| -> [u8; freed_watch::PATTERN] { std::array::from_fn(|i| key[i] ^ x) };
        let (key_hex, secret_hex) = (hex(&key), hex(&secret));
        let patterns = [window(&key), pad(0x36), pad(0x5c), window(key_hex.as_bytes()), window(&secret), window(secret_hex.as_bytes())];
        drop((key_hex, secret_hex));
        let code_text = String::from_utf8(code.to_vec()).expect("digits");
        let body = hex(&crate::sha256::sha256(b""));
        let nonces: Vec<String> = (0..20).map(|n| format!("residue-{n:04}")).collect();
        freed_watch::arm(&patterns);
        pair_finish_at(&session, &code_text, &id, &public_b64, 1_300).expect("paired");
        for nonce in &nonces {
            let ts = now_s();
            let sig = test_sign(&key, "GET", "/link/manifest", ts, nonce, &body);
            assert!(verify_signature(&id, b"GET", b"/link/manifest", ts.to_string().as_bytes(), nonce.as_bytes(), b"", sig.as_bytes()));
        }
        assert!(host_proof(&id, "c0ffee00").is_some());
        assert_eq!(library_event_messages().len(), 2);
        // the list grows past its room with the key in it
        with_state(|s| {
            for n in 0x60..0x6cu8 {
                peers_push(&mut s.peers, more(n));
            }
            assert!(save_locked(s));
        });
        // computers forgotten: the last, then the first, so the paired one moves down and leaves its old place
        for n in 0x60..0x6cu8 {
            assert!(forget(&PeerId(format!("{n:02x}").repeat(8))));
        }
        assert!(forget(&PeerId("ee".repeat(8))));
        assert_eq!(with_state(|s| s.peers.iter().map(|p| p.id.clone()).collect::<Vec<_>>()), vec![id.clone()]);
        // and the list freed whole, its spare room with it
        let list = with_state(|s| std::mem::take(&mut s.peers));
        drop(list);
        let hits = freed_watch::disarm();
        assert_eq!(hits, 0, "{hits} block(s) given back with a copy of the link key or the device secret in them");
        state_fresh();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A signed request's time is the computer's, read before any check: one at either end of i64, or that far from
    /// now, is out of the window (refused, never an overflow: a test build checks overflows and would panic), and a
    /// right signature does not bring it in.
    #[test]
    fn a_time_at_the_ends_of_i64_is_refused_not_overflowed() {
        let dir = device_ready("skew");
        let (id, key) = ("ab".repeat(8), [3u8; 32]);
        test_pair(&id, key);
        let now = now_s();
        let body = hex(&crate::sha256::sha256(b""));
        for (n, ts) in [i64::MIN, i64::MIN + 1, i64::MAX, now.wrapping_add(i64::MIN), now.wrapping_sub(i64::MAX), now - CLOCK_SKEW_S - 1, now + CLOCK_SKEW_S + 1].into_iter().enumerate() {
            let nonce = format!("skew-nonce-{n}");
            let sig = test_sign(&key, "GET", "/link/manifest", ts, &nonce, &body);
            assert!(!verify_signature(&id, b"GET", b"/link/manifest", ts.to_string().as_bytes(), nonce.as_bytes(), b"", sig.as_bytes()), "{ts}");
        }
        // the window's own ends are in
        for (n, ts) in [now - CLOCK_SKEW_S + 2, now + CLOCK_SKEW_S - 2].into_iter().enumerate() {
            let nonce = format!("edge-nonce-{n}");
            let sig = test_sign(&key, "GET", "/link/manifest", ts, &nonce, &body);
            assert!(verify_signature(&id, b"GET", b"/link/manifest", ts.to_string().as_bytes(), nonce.as_bytes(), b"", sig.as_bytes()), "{ts}");
        }
        // and the nonces kept are read with the same distance (an entry far off is let go, never an overflow)
        with_state(|s| {
            s.seen.push(([9u8; 16], i64::MIN, [9u8; 8]));
            s.seen_floors.push((peer_tag(&id), i64::MIN));
            assert!(nonce_fresh(s, &id, b"after-the-ends", now, now));
            assert!(!s.seen.iter().any(|&(_, t, _)| t == i64::MIN) && s.seen_floors.is_empty());
        });
        state_fresh();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A viewer a paired computer's link session let in stops watching when the computer is forgotten, when every
    /// computer is, when the link goes off and when the Kindle goes to sleep: its child is stopped and its connection
    /// closes. A viewer of Share's Live view goes on through all of them.
    #[test]
    fn a_forgotten_or_ended_link_viewer_stops_watching() {
        use std::io::Read;
        use std::os::fd::AsRawFd;
        use std::os::unix::net::UnixStream;
        use crate::live::{live_end_link_viewers, live_link_viewers, live_start, live_stop, live_take_pen_viewer, live_take_viewer, live_viewers};
        let (a, b) = ("aa".repeat(8), "bb".repeat(8));
        let dir = device_ready("viewers");
        with_state(|s| {
            for id in [&a, &b] {
                peers_push(&mut s.peers, Peer { id: id.clone(), name: "Desk".to_string(), pubkey: [1; 32], key: [2; 32], paired_at: 0, last_seen: 0 });
            }
        });
        live_stop();
        assert_eq!(live_start(64, 64), 0);
        // a viewer for a connection: our end comes back, the child holds the other
        let take = |pen: bool, link: Option<&str>| {
            let (ours, theirs) = UnixStream::pair().expect("pair");
            let taken = if pen { live_take_pen_viewer(theirs.as_raw_fd(), link) } else { live_take_viewer(theirs.as_raw_fd(), link) };
            assert!(taken, "a viewer");
            ours.set_read_timeout(Some(std::time::Duration::from_millis(300))).expect("timeout");
            ours
        };
        // whether its viewer is gone: what it sent read, then the end of the connection (a live one sends on, or
        // waits: the read times out)
        let ended = |c: &mut UnixStream| {
            let mut buf = [0u8; 65536];
            for _ in 0..200 {
                match c.read(&mut buf) {
                    Ok(0) => return true,
                    Ok(_) => continue,
                    Err(_) => return false,
                }
            }
            false
        };
        let mut share = take(false, None);
        let ends: [(&str, &dyn Fn()); 4] = [
            ("Forget", &|| assert!(forget(&PeerId(a.clone())))),
            ("Forget all", &|| assert!(forget_all())),
            ("the link off", &|| crate::httpd::httpd_release(crate::httpd::HTTPD_LINK)),
            ("sleep", &|| crate::httpd::httpd_link_live_end()),
        ];
        for (what, end) in ends {
            with_state(|s| {
                for id in [&a, &b] {
                    if !s.peers.iter().any(|p| &p.id == id) {
                        peers_push(&mut s.peers, Peer { id: id.clone(), name: "Desk".to_string(), pubkey: [1; 32], key: [2; 32], paired_at: 0, last_seen: 0 });
                    }
                }
            });
            let mut tiles = take(false, Some(&a));
            let mut pen = take(true, Some(&a));
            assert_eq!((live_link_viewers(), live_viewers()), (1, 2), "{what}: watching");
            end();
            assert_eq!(live_link_viewers(), 0, "{what}: no paired computer watches");
            assert!(ended(&mut tiles) && ended(&mut pen), "{what}: its connections closed");
            assert_eq!(live_viewers(), 1, "{what}: Share's viewer goes on");
            assert!(!ended(&mut share), "{what}: and still watches");
        }
        // one computer's end leaves another's viewer
        let mut theirs = take(true, Some(&b));
        assert_eq!(live_end_link_viewers(Some(&a)), 0);
        assert!(!ended(&mut theirs));
        assert_eq!(live_end_link_viewers(Some(&b)), 1);
        assert!(ended(&mut theirs));
        live_stop();
        assert!(ended(&mut share), "live view off: every viewer ends");
        state_fresh();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A forked child's copy of the link's secrets is zeroed, and it never reads the key file again; the process
    /// that holds them makes no core file.
    #[test]
    fn a_child_holds_no_link_secret_and_no_core_is_written() {
        let dir = device_ready("wipe");
        with_state(|s| {
            peers_push(&mut s.peers, Peer { id: "cd".repeat(8), name: "Desk".to_string(), pubkey: [3; 32], key: [4; 32], paired_at: 0, last_seen: 0 });
            s.card.code = *b"123456";
        });
        assert!(with_state(|s| save_locked(s)));
        wipe_in_child();
        with_state(|s| {
            assert!(s.secret.iter().all(|&b| b == 0) && s.peers.is_empty() && s.card.code == [0; 6] && s.loaded);
        });
        ensure_loaded();
        assert!(with_state(|s| s.secret.iter().all(|&b| b == 0) && s.peers.is_empty()), "the key file is not read again");
        assert!(!verify_signature(&"cd".repeat(8), b"GET", b"/link/manifest", now_s().to_string().as_bytes(), b"nonce-wiped", b"", b"00"));
        // (the key file itself is untouched: the UI process reads it back)
        state_fresh();
        ensure_loaded();
        assert_eq!(with_state(|s| (s.secret, s.peers.len())), ([0x42u8; 32], 1));
        #[cfg(unix)]
        {
            let mut core = libc::rlimit { rlim_cur: 1, rlim_max: 1 };
            // SAFETY: getrlimit writes one rlimit into core, which we own.
            assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut core) }, 0);
            assert_eq!(core.rlim_cur, 0, "no core file");
        }
        state_fresh();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The link stops only streams it turned on: closing its Live view, or Share's screen opening Live view on top
    /// of the link's, leaves Share's streams alone.
    #[test]
    fn the_link_never_stops_shares_live_view() {
        live_forgotten();
        live_hang_up();
        assert!(!live_hung_up(), "nothing the link turned on");
        live_ask();
        live_hang_up();
        assert!(!live_asked() && !live_hung_up(), "an ask taken back");
        live_ask();
        assert!(live_asked());
        live_began(1_000);
        live_shared();
        assert!(!live_running(), "Share's screen took Live view over");
        live_hang_up();
        assert!(!live_hung_up());
        assert!(!live_idle(1_000_000));
        live_forgotten();
    }

    #[test]
    fn live_view_stops_when_the_computer_says_so() {
        live_ask();
        assert!(live_asked());
        live_began(1_000);
        assert!(live_running());
        live_hang_up();
        assert!(live_hung_up());
        live_forgotten();
        assert!(!live_hung_up() && !live_running() && !live_asked());
    }

    /// Just started and nobody has connected yet is not idle, however the two readings line up:
    /// a tick reads its now before it starts the streams (which takes a moment), so a viewer's
    /// later reading, or a start stored as the tick's own, must never wrap round into a stop at once.
    #[test]
    fn live_view_is_not_idle_the_tick_it_starts() {
        live_forgotten();
        live_ask();
        live_began(1_000);
        assert!(!live_idle(999));
        assert!(!live_idle(1_000));
        assert!(!live_idle(1_000 + LIVE_NONE_MS));
        assert!(live_idle(1_001 + LIVE_NONE_MS));
        live_forgotten();
        assert!(!live_idle(1_002 + LIVE_NONE_MS));
    }

    /// The wire format the computer reads: the Kindle's id, the run's boot and the counter are
    /// signed with that computer's link key, so an event cannot be forged or replayed as newer.
    #[test]
    fn change_events_carry_the_link_keys_signature() {
        let key = [7u8; 32];
        with_state(|s| {
            s.id = "abababababababab".to_string();
            s.event_boot = "0123456789abcdef".to_string();
            s.peers.clear();
            peers_push(&mut s.peers, Peer {
                id: "cdcdcdcdcdcdcdcd".to_string(),
                name: "Test".to_string(),
                pubkey: [1u8; 32],
                key,
                paired_at: 0,
                last_seen: 0,
            });
        });
        EVENT_SERIAL.store(6, SeqCst); // the next event is serial 7, the fixed vector's

        // (linkfind.rs sends each of these as one datagram: linkfind's own test)
        let messages: Vec<String> = library_event_messages().into_iter().map(|(_, text)| text).collect();
        assert_eq!(messages.len(), 1);
        let text = messages[0].as_str();
        assert!(text.starts_with(EVENT_PREFIX));
        let body = &text[EVENT_PREFIX.len()..];
        assert!(body.contains("\"id\":\"abababababababab\""));
        assert!(body.contains("\"boot\":\"0123456789abcdef\""));
        assert!(body.contains("\"serial\":7"));

        // The HMAC is Napture's: hmac-sha256(key, "grimoire-event-v1:<id>:<boot>:<serial>").
        // The literal is Node's own result for this key and text, so the two sides agree on it.
        let at = body.find("\"sig\":\"").expect("signature") + 7;
        let sig = &body[at..at + 64];
        assert_eq!(
            sig,
            "5f26d0d7de2eaf43b7e5ae28e2e4383cdaf2cf1b47b69ac17507b75a0e8cf618"
        );

        with_state(|s| s.peers.clear());
    }

    /// Each paired computer has its own link key: one datagram carries a signature only that
    /// computer can check, so a Kindle event cannot be replayed to another pairing.
    #[test]
    fn change_events_are_signed_for_each_paired_computer() {
        let first = [7u8; 32];
        let second = [9u8; 32];
        with_state(|s| {
            s.id = "abababababababab".to_string();
            s.event_boot = "0123456789abcdef".to_string();
            s.peers.clear();
            peers_push(&mut s.peers, Peer {
                id: "cdcdcdcdcdcdcdcd".to_string(),
                name: "First".to_string(),
                pubkey: [1u8; 32],
                key: first,
                paired_at: 0,
                last_seen: 0,
            });
            peers_push(&mut s.peers, Peer {
                id: "efefefefefefefef".to_string(),
                name: "Second".to_string(),
                pubkey: [2u8; 32],
                key: second,
                paired_at: 0,
                last_seen: 0,
            });
        });

        // Two peers, one message each.
        let messages: Vec<String> = library_event_messages().into_iter().map(|(_, text)| text).collect();
        assert_eq!(messages.len(), 2);

        // Every datagram names this Kindle and one serial; its signature is the HMAC of that
        // serial's text under that computer's key. The two keys sign the same text differently.
        let body = &messages[0][EVENT_PREFIX.len()..];
        let serial: u32 = body
            .split("\"serial\":")
            .nth(1)
            .expect("serial")
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .expect("number");
        let text = format!("grimoire-event-v1:abababababababab:0123456789abcdef:{serial}");
        let sig_of = |m: &str| {
            let at = m.find("\"sig\":\"").expect("signature") + 7;
            m[at..at + 64].to_string()
        };
        let expected = |key: [u8; 32]| hmac_hex(&key, &[text.as_bytes()]);
        let first_sig = sig_of(&messages[0]);
        let second_sig = sig_of(
            messages
                .iter()
                .find(|m| !m.contains(&first_sig))
                .expect("the second peer's event"),
        );
        assert_eq!(first_sig, expected(first));
        assert_eq!(second_sig, expected(second));
        assert_ne!(first_sig, second_sig);
        assert_ne!(first_sig, expected(second));

        with_state(|s| s.peers.clear());
    }

    /// Nothing is sent, and no serial is used up, when no computer is paired.
    #[test]
    fn change_events_need_a_paired_computer() {
        with_state(|s| s.peers.clear());
        let serial = EVENT_SERIAL.load(SeqCst);
        assert!(library_event_messages().is_empty());
        assert_eq!(EVENT_SERIAL.load(SeqCst), serial);
    }

    #[test]
    fn signatures_compare_every_byte() {
        assert!(same_bytes(b"abc", b"abc"));
        assert!(!same_bytes(b"abc", b"abd"));
        assert!(!same_bytes(b"abc", b"ab"));
    }

    #[test]
    fn signatures_need_the_key() {
        let key = [5u8; 32];
        let body = b"{\"x\":1}";
        let sig = hmac(
            &key,
            &[b"GET", b"\n", b"/link/manifest", b"\n", b"1700000000", b"\n", b"abcd1234", b"\n", hex(&crate::sha256::sha256(body)).as_bytes()],
        );
        assert_ne!(hex(&sig), hex(&[0u8; 32]));
    }
}

// --- The device's name, and the scenarios' Napture (sim builds) ------------

/// The name the link announces and answers with: the device's own (library.rs `device_name`, given once the link is
/// on), at most 64 characters, with no control character and no quote. Until it is given, the platform's.
pub fn set_device_name(name: &str) {
    let clean: String = name.chars().filter(|c| !c.is_control() && *c != '"' && *c != '\\').take(64).collect::<String>().trim().to_string();
    if clean.is_empty() {
        return;
    }
    with_state(|s| s.name = clean);
}

/// The name the link announces now.
pub fn device_name_now() -> String {
    with_state(|s| s.name.clone())
}

/// The scenarios' Napture: what a computer did, for the script's probes.
#[cfg(feature = "sim")]
#[derive(Default)]
struct SimNapture {
    /// the session and name of the newest begin that was taken
    session: String,
    name: String,
    /// what each begin got: "ok" or "refused"
    begins: Vec<&'static str>,
    /// the user's answers, in order ("pdf yes", "live no", ...)
    answers: Vec<&'static str>,
}

#[cfg(feature = "sim")]
static SIM: Mutex<Option<SimNapture>> = Mutex::new(None);

#[cfg(feature = "sim")]
fn sim<R>(f: impl FnOnce(&mut SimNapture) -> R) -> R {
    let mut guard = SIM.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(SimNapture::default))
}

/// A user's answer to a question the link asked, for the scenarios' `link.answers`.
#[cfg(feature = "sim")]
fn sim_answered(what: &'static str) {
    sim(|n| n.answers.push(what));
}

/// A computer's id, made from its name: two names are two computers.
#[cfg(feature = "sim")]
fn sim_id(name: &str) -> String {
    hex(&crate::sha256::sha256(name.as_bytes())[..8])
}

#[cfg(feature = "sim")]
fn sim_pub() -> String {
    x25519_public(&[7u8; 32]).map(|p| base64(&spki_wrap(&p))).unwrap_or_default()
}

/// A script's `link VERB ARGS` line (docs/SIM.md), the computer's side of the real pairing, PDF and Live view code:
/// `begin NAME` (a computer asks to pair: taken only while the card is open), `code right` / `code wrong` (it types
/// the card's code, or another), `peer NAME` (a computer paired already), `pdf SIZE NAME` (the first paired computer
/// sent a PDF, which then waits for the Kindle's yes), `live` (it starts watching). False for a line it does not know.
#[cfg(feature = "sim")]
pub fn sim_link(verb: &str, rest: &str) -> bool {
    let rest = rest.trim();
    let name = if rest.is_empty() { "Napture" } else { rest };
    match verb {
        "begin" => {
            match pair_begin(&sim_id(name), name, &sim_pub()) {
                Ok(session) => sim(|n| {
                    n.begins.push("ok");
                    n.session = session;
                    n.name = name.to_string();
                }),
                Err(_) => sim(|n| n.begins.push("refused")),
            }
            true
        }
        "peer" => {
            ensure_loaded();
            let Some(pubkey) = x25519_public(&[7u8; 32]) else { return false };
            let id = sim_id(name);
            with_state(|s| {
                peers_retain(&mut s.peers, |p| p.id != id);
                peers_push(&mut s.peers, Peer { id, name: shown_name(name), pubkey, key: crate::sha256::sha256(name.as_bytes()), paired_at: now_s(), last_seen: 0 });
                save_locked(s);
            });
            true
        }
        "code" => {
            let (session, name) = sim(|n| (n.session.clone(), n.name.clone()));
            let code = with_state(|s| s.card.code);
            let typed = match rest {
                "right" => code,
                "wrong" => {
                    let mut c = code;
                    c[5] = b'0' + (c[5].wrapping_sub(b'0') + 1) % 10;
                    c
                }
                _ => return false,
            };
            let _ = pair_finish(&session, std::str::from_utf8(&typed).unwrap_or(""), &sim_id(&name), &sim_pub());
            true
        }
        "pdf" => {
            let (size, file) = rest.split_once(' ').unwrap_or((rest, ""));
            let Ok(size) = size.parse::<u64>() else { return false };
            let Some(peer) = peers().into_iter().next() else { return false };
            crate::httpd::link_held_for_sim(file, size, &peer.id.0, &peer.name)
        }
        "live" => {
            let Some(peer) = peers().into_iter().next() else { return false };
            // (each `live` is a computer starting to watch afresh, as a new Live view is in Napture)
            watch_drop(Some(&peer.id.0));
            live_request(&peer.id.0, now_ms());
            true
        }
        _ => false,
    }
}

/// The scenarios' keys for the link's side (docs/SIM.md): `link.begins` (each begin's answer, ok or refused, joined
/// by |), `link.answers` (the user's answers), `link.peers` (the paired computers' names), `link.name` (the name the
/// link announces). None for another key.
#[cfg(feature = "sim")]
pub fn sim_probe(key: &str) -> Option<String> {
    match key {
        "begins" => Some(sim(|n| n.begins.join("|"))),
        "answers" => Some(sim(|n| n.answers.join("|"))),
        "peers" => Some(peers().iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join("|")),
        "name" => Some(device_name_now()),
        "announcing" => Some(if crate::linkfind::announcing() { "1" } else { "0" }.to_string()),
        _ => None,
    }
}
