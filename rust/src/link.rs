//! Link to Napture: a paired computer reads this Kindle's notebooks without the Share screen.
//!
//! Share and Live view keep the server up only while their screen is open, and their pairing is a
//! one-session code. A link is the opposite: a device (Napture, in another repository) pairs once,
//! with a code shown here, and stays paired across restarts. The pair is a key, not a token, so the
//! computer's requests are signed (HMAC-SHA256) rather than carrying a session cookie.
//!
//! The shape is Syncthing's, scaled down to two devices:
//!
//! * `link.ini` (in `grimoire/.link`) holds this Kindle's X25519 secret and the paired computers'
//!   public keys and derived link keys; nothing else is needed to answer after a restart.
//! * A thread (linkfind.rs) announces the Kindle over UDP 47823 (`GRIMOIRE-LINK/1 {...}`) and answers
//!   probes, so the computer never types an IP address. The thread lives only while the link is on and
//!   the Kindle is awake.
//! * `POST /link/pair/begin`, then a 6-digit code shown in a toast here, then
//!   `POST /link/pair/finish`: the code authenticates an X25519 exchange, so a machine in the middle
//!   cannot complete the pairing even though the network is plain HTTP.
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
/// How long a shown code is good for: long enough to type on a computer, short enough to expire.
const PAIR_LIFETIME_S: i64 = 300;
/// A signed request's timestamp may be this far off before it is refused.
const CLOCK_SKEW_S: i64 = 300;
/// Nonces remembered for replay refusal; an entry older than CLOCK_SKEW_S is dropped.
const SEEN_MAX: usize = 256;
/// Wrong codes a pending pairing takes before it is thrown away: six digits guessed one by one
/// would otherwise fall in a few minutes.
const PAIR_ATTEMPTS: u32 = 5;
/// A change in the Library is sent to the paired computers as this datagram.
const EVENT_PREFIX: &str = "GRIMOIRE-LINK-EVENT/1 ";

/// One paired computer.
#[derive(Clone)]
struct Peer {
    id: String,
    name: String,
    /// the computer's X25519 public key, 32 bytes
    pubkey: [u8; 32],
    /// the link key both sides derived at pairing
    key: [u8; 32],
}

/// A pairing waiting for its code.
struct Pending {
    session: String,
    code: String,
    client_id: String,
    client_name: String,
    client_pub: [u8; 32],
    expires: i64,
    /// wrong codes tried so far
    attempts: u32,
}

struct State {
    /// this Kindle's X25519 secret (32 bytes)
    secret: [u8; 32],
    id: String,
    name: String,
    peers: Vec<Peer>,
    pending: Option<Pending>,
    /// this run's name for a stream of change events: a restart starts a new one, so the computer
    /// does not take the counter going back to 1 for a replay
    event_boot: String,
    /// (nonce, when it was used), oldest first
    seen: Vec<(String, i64)>,
    /// what the app should toast next (the pairing code)
    notice: Option<String>,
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
            id: String::new(),
            name: "Kindle Scribe".to_string(),
            peers: Vec::new(),
            pending: None,
            event_boot: hex(&random_bytes(8).unwrap_or_else(|| vec![0x5a; 8])),
            seen: Vec::new(),
            notice: None,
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

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&crate::sha256::sha256(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::new();
    let mut outer = Vec::new();
    for i in 0..64 {
        inner.push(block[i] ^ 0x36);
        outer.push(block[i] ^ 0x5c);
    }
    for part in parts {
        inner.extend_from_slice(part);
    }
    outer.extend_from_slice(&crate::sha256::sha256(&inner));
    crate::sha256::sha256(&outer)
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
    diff == 0
}

/// HKDF-SHA256 (RFC 5869) for one 32-byte output, as Napture's crypto.hkdfSync does it.
fn hkdf_sha256(shared: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
    let prk = hmac(salt, &[shared]);
    hmac(&prk, &[info, &[0x01]])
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

fn format_code(code: &str) -> String {
    if code.len() == 6 {
        format!("{} {}", &code[..3], &code[3..])
    } else {
        code.to_string()
    }
}

// --- The peer file ----------------------------------------------------------

fn state_path() -> String {
    format!("{}/.link/state", crate::store::store_root())
}

fn state_dir() -> String {
    format!("{}/.link", crate::store::store_root())
}

fn ensure_loaded() {
    with_state(|s| {
        if s.loaded {
            return;
        }
        s.loaded = true;
        if let Ok(text) = std::fs::read_to_string(state_path()) {
            for line in text.lines() {
                let mut parts = line.splitn(5, ' ');
                match parts.next() {
                    Some("device") => {
                        let id = parts.next().unwrap_or("");
                        let secret = parts.next().unwrap_or("");
                        let name = parts.next().unwrap_or("");
                        if id.len() >= 16 && id.len() <= 64 && id.bytes().all(|c| c.is_ascii_hexdigit()) {
                            s.id = id.to_string();
                        }
                        if let Some(bytes) = unhex(secret).filter(|b| b.len() == 32) {
                            s.secret.copy_from_slice(&bytes);
                        }
                        if !name.is_empty() {
                            s.name = name.to_string();
                        }
                    }
                    Some("peer") => {
                        let id = parts.next().unwrap_or("");
                        let key = parts.next().unwrap_or("");
                        let pubkey = parts.next().unwrap_or("");
                        let name = parts.next().unwrap_or("Napture").trim();
                        if id.len() < 16 || id.len() > 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                            continue;
                        }
                        let Some(key) = unhex(key).filter(|b| b.len() == 32) else { continue };
                        let Some(pubkey) = unbase64(pubkey).and_then(|bytes| spki_unwrap(&bytes)) else { continue };
                        let mut link_key = [0u8; 32];
                        link_key.copy_from_slice(&key);
                        s.peers.push(Peer {
                            id: id.to_string(),
                            name: if name.is_empty() { "Napture".to_string() } else { name.to_string() },
                            pubkey,
                            key: link_key,
                        });
                    }
                    _ => {}
                }
            }
        }
        if s.secret.iter().all(|&b| b == 0) {
            if let Some(bytes) = random_bytes(32) {
                s.secret.copy_from_slice(&bytes);
            }
        }
        if s.id.is_empty() {
            if let Some(public) = x25519_public(&s.secret) {
                s.id = device_id(&public);
            }
        }
        save_locked(s);
    });
}

fn save_locked(s: &State) {
    let Some(name) = s.name.split(|c| c == '\n' || c == '\r').next() else { return };
    let mut text = String::new();
    text.push_str("# Grimoire link (Napture). The secret never leaves this Kindle.\n");
    text.push_str(&format!("device {} {} {}\n", s.id, hex(&s.secret), name));
    for peer in &s.peers {
        let peer_name = peer.name.split(|c| c == '\n' || c == '\r').next().unwrap_or("Napture");
        text.push_str(&format!(
            "peer {} {} {} {}\n",
            peer.id,
            hex(&peer.key),
            base64(&spki_wrap(&peer.pubkey)),
            peer_name
        ));
    }
    let _ = std::fs::create_dir_all(state_dir());
    // The link keys are as private as the notebooks: owner-only.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(state_dir()) {
            let mut perms = meta.permissions();
            perms.set_mode(0o700);
            let _ = std::fs::set_permissions(state_dir(), perms);
        }
    }
    let path = state_path();
    if std::fs::write(&path, text).is_err() {
        qlog!("link: could not write %s", &path);
    }
    // The link keys are as private as the notebooks: owner-only.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(&path, perms);
        }
    }
}

// --- Pairing ----------------------------------------------------------------

/// Starts a pairing, shows its code here, and returns the session the computer must finish with.
pub fn pair_begin(client_id: &str, client_name: &str, client_pub_b64: &str) -> Option<String> {
    ensure_loaded();
    if client_id.len() < 16 || client_id.len() > 64 || !client_id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let client_key = unbase64(client_pub_b64).and_then(|der| spki_unwrap(&der))?;

    let session = hex(&random_bytes(16)?);
    let value = random_bytes(4)?;
    let number = u32::from_be_bytes([value[0], value[1], value[2], value[3]]) % 1_000_000;
    let code = format!("{:06}", number);
    let name: String = client_name
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    let name = if name.trim().is_empty() { "Napture".to_string() } else { name };

    with_state(|s| {
        s.pending = Some(Pending {
            session: session.clone(),
            code: code.clone(),
            client_id: client_id.to_string(),
            client_name: name,
            client_pub: client_key,
            expires: now_s() + PAIR_LIFETIME_S,
            attempts: 0,
        });
        s.notice = Some(format!(
            "{} {}",
            tr("Napture link code:"),
            format_code(&code)
        ));
    });
    qlog!("link: pairing started (a code is on screen)");
    Some(session)
}

/// Finishes a pairing: the code proves the exchange, and the derived key is kept for good.
/// Returns (this Kindle's id, its name, its public key base64, the proof the computer checks).
pub fn pair_finish(
    session: &str,
    code: &str,
    client_id: &str,
    _client_name: &str,
    client_pub_b64: &str,
) -> Option<(String, String, String, String)> {
    ensure_loaded();
    let client_key = unbase64(client_pub_b64).and_then(|der| spki_unwrap(&der))?;

    let (secret, id, name) = with_state(|s| (s.secret, s.id.clone(), s.name.clone()));
    let public = x25519_public(&secret)?;
    let public_b64 = base64(&spki_wrap(&public));

    let mut proof = String::new();
    let mut exhausted = false;
    let ok = with_state(|s| {
        let Some(pending) = s.pending.as_mut() else { return false };
        if pending.session != session || now_s() > pending.expires {
            return false;
        }
        if pending.code != code.trim() || pending.client_id != client_id || pending.client_pub != client_key {
            pending.attempts = pending.attempts.saturating_add(1);
            exhausted = pending.attempts >= PAIR_ATTEMPTS;
            return false;
        }
        let Some(shared) = x25519_shared(&secret, &client_key) else { return false };
        let salt = format!("{}:{}", session, code.trim());
        let key = hkdf_sha256(&shared, salt.as_bytes(), b"grimoire-link-v1");
        proof = hmac_hex(&key, &[b"grimoire-pair-v1:", session.as_bytes()]);

        let peer = Peer {
            id: client_id.to_string(),
            name: pending.client_name.clone(),
            pubkey: client_key,
            key,
        };
        // TRANSLATORS: the toast on the Kindle when a computer finishes pairing, then its name
        // ("Linked to lucbook").
        let linked = format!("{} {}", tr("Linked to"), peer.name);
        s.peers.retain(|p| p.id != peer.id);
        s.peers.push(peer);
        s.pending = None;
        s.notice = Some(linked);
        save_locked(s);
        true
    });
    if !ok {
        if exhausted {
            // A new code has to be shown on the Kindle; guesses against this one stop here.
            with_state(|s| s.pending = None);
            qlog!("link: pairing cancelled after too many wrong codes");
        }
        return None;
    }
    qlog!("link: a computer paired");
    Some((id, name, public_b64, proof))
}

/// Cancels a pending pairing (link turned off, say).
pub fn pair_cancel() {
    with_state(|s| {
        s.pending = None;
        s.notice = None;
    });
}

/// The code the app should show, once.
pub fn take_notice() -> Option<String> {
    with_state(|s| s.notice.take())
}

/// Forgets a paired computer.
pub fn unlink(peer_id: &str) {
    ensure_loaded();
    with_state(|s| {
        s.peers.retain(|p| p.id != peer_id);
        save_locked(s);
    });
    qlog!("link: a computer was unlinked");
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
    if (now_s() - timestamp).abs() > CLOCK_SKEW_S {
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
    with_state(|s| {
        let now = now_s();
        s.seen.retain(|(_, at)| now - *at <= CLOCK_SKEW_S);
        if s.seen.iter().any(|(used, _)| *used == nonce) {
            return false;
        }
        if s.seen.len() >= SEEN_MAX {
            s.seen.remove(0);
        }
        s.seen.push((nonce, now));
        true
    })
}

// --- The screen, for a paired computer's mirror -----------------------------

/// When a computer last asked for a frame (ms), and when the screen was last copied.
static MIRROR_LAST_MS: AtomicU32 = AtomicU32::new(0);
static SCREEN_COPY_MS: AtomicU32 = AtomicU32::new(0);
/// The screen at half size, as last copied while a mirror watched it.
static SCREEN: Mutex<Option<Canvas>> = Mutex::new(None);

/// Whether a computer asked for a frame in the last few seconds.
pub fn mirror_wanted(now: u32) -> bool {
    let last = MIRROR_LAST_MS.load(SeqCst);
    last != 0 && now.wrapping_sub(last) < 4000
}

/// A mirror asked just now: keep the screen fresh for a moment longer.
pub fn note_mirror_request(now: u32) {
    MIRROR_LAST_MS.store(now, SeqCst);
}

/// Copies the screen at half size, at most every 400 ms, while a mirror watches: a quarter of the
/// pixels keeps the PNG small and the copy cheap on the Kindle.
pub fn publish_screen(screen: &Canvas, now: u32) {
    if !mirror_wanted(now) || screen.w < 2 || screen.h < 2 {
        return;
    }
    let last = SCREEN_COPY_MS.load(SeqCst);
    if last != 0 && now.wrapping_sub(last) < 400 {
        return;
    }
    SCREEN_COPY_MS.store(now, SeqCst);

    let (w, h) = (screen.w / 2, screen.h / 2);
    let stride = screen.stride as usize;
    let mut px = vec![0u8; w as usize * h as usize];
    for y in 0..h as usize {
        let row = (y * 2) * stride;
        for x in 0..w as usize {
            let i = row + x * 2;
            let a = screen.px.get(i).copied().unwrap_or(255) as u16;
            let b = screen.px.get(i + 1).copied().unwrap_or(a as u8) as u16;
            let c = screen.px.get(i + stride).copied().unwrap_or(a as u8) as u16;
            let d = screen.px.get(i + stride + 1).copied().unwrap_or(a as u8) as u16;
            px[y * w as usize + x] = ((a + b + c + d) / 4) as u8;
        }
    }
    let mut guard = SCREEN.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(Canvas { px, w, h, stride: w, clip: Rect::new(0, 0, w, h) });
}

/// The last copy, for the PNG route: its pixels (row-major, w wide) and size.
pub fn screen_frame() -> Option<(Vec<u8>, i32, i32)> {
    let guard = SCREEN.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|c| (c.px.clone(), c.w, c.h))
}

// --- Live view, for a paired computer ---------------------------------------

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
/// taken even from 2: the streams may have stopped under them (Live view ends itself, the Kindle
/// slept), and the next tick starts them again.
pub fn live_ask() {
    LIVE_LINK.store(1, SeqCst);
}

/// Whether the app should turn the streams on now.
pub fn live_asked() -> bool {
    LIVE_LINK.load(SeqCst) == 1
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
    LIVE_LINK.store(3, SeqCst);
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
    let (id, name) = with_state(|s| (s.id.clone(), s.name.clone()));
    let public = with_state(|s| x25519_public(&s.secret))?;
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

/// One change event for every paired computer, each signed with that computer's link key: the
/// event's name is public, but only the Kindle that holds a pairing key can ask its shelf to look
/// again. None (and no serial used up) when no computer is paired.
pub(crate) fn library_event_messages() -> Vec<String> {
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
                format!(
                    "{}{{\"v\":{},\"id\":\"{}\",\"boot\":\"{}\",\"serial\":{},\"sig\":\"{}\"}}",
                    EVENT_PREFIX, PROTOCOL_VERSION, s.id, s.event_boot, serial, sig
                )
            })
            .collect::<Vec<String>>()
    })
}

/// For linkfind.rs's test: the computers paired, one per link key (none clears them).
#[cfg(test)]
pub(crate) fn test_pair_for_events(keys: &[[u8; 32]]) {
    with_state(|s| {
        s.id = "abababababababab".to_string();
        s.peers = keys
            .iter()
            .enumerate()
            .map(|(i, key)| Peer { id: format!("{i:016x}"), name: format!("Test {i}"), pubkey: [1u8; 32], key: *key })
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

    #[test]
    fn the_mirror_keeps_a_half_size_screen_while_watched() {
        let mut screen = Canvas::default();
        crate::canvas::canvas_init(&mut screen, 4, 4);
        for b in screen.px.iter_mut() {
            *b = 90;
        }
        note_mirror_request(1_000);
        publish_screen(&screen, 1_000);
        let (px, w, h) = screen_frame().expect("a frame");
        assert_eq!((w, h), (2, 2));
        assert_eq!(px, vec![90; 4]);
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
            s.peers.push(Peer {
                id: "cdcdcdcdcdcdcdcd".to_string(),
                name: "Test".to_string(),
                pubkey: [1u8; 32],
                key,
            });
        });
        EVENT_SERIAL.store(6, SeqCst); // the next event is serial 7, the fixed vector's

        // (linkfind.rs sends each of these as one datagram: linkfind's own test)
        let messages = library_event_messages();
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
            s.peers.push(Peer {
                id: "cdcdcdcdcdcdcdcd".to_string(),
                name: "First".to_string(),
                pubkey: [1u8; 32],
                key: first,
            });
            s.peers.push(Peer {
                id: "efefefefefefefef".to_string(),
                name: "Second".to_string(),
                pubkey: [2u8; 32],
                key: second,
            });
        });

        // Two peers, one message each.
        let messages = library_event_messages();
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

// ===========================================================================================================
// MERGE-ME (UI lane, branch 449-ui): stand-ins for the SERVER lane's contract, so the Kindle's side (linkui.rs,
// Settings, app.rs) builds and its scenarios run before the SERVER lane's link.rs is merged. The SERVER lane's
// functions replace this whole block: the same names, types and meanings. Two extras the UI lane asks the SERVER
// lane to keep: `set_device_name` (the name the link announces and answers with comes from the device's own
// name, not a fixed "Kindle Scribe") and, in sim builds, `sim_link` / `sim_probe` (the scenarios' Napture).
// ===========================================================================================================

/// A paired computer's id (the id it sent when it paired).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerId(pub String);

/// Where the pairing card is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PairPhase {
    /// open; no computer has asked to pair yet
    Waiting,
    /// a computer asked: the code to type in Napture (six digits, as ASCII digits or as their values 0 to 9)
    Code { code: [u8; 6] },
    /// too many wrong codes: no pairing until `until` (now_ms's clock)
    Locked { until: u32 },
    /// the computer with this name paired
    Paired { name: String },
    /// the card's pairing is over (it timed out, or the card was closed)
    Ended,
}

/// The pairing card's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairCard {
    pub phase: PairPhase,
}

/// A paired computer, for Settings > Paired computers. Dates are unix seconds, 0 for unknown or never.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerInfo {
    pub id: PeerId,
    pub name: String,
    pub paired_at: i64,
    pub last_seen: i64,
}

/// A PDF a paired computer sent, kept until the user says yes (import) or no (delete).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushOffer {
    pub name: String,
    pub size: u64,
    pub peer_name: String,
}

/// A paired computer asks to watch the screen (Live view over the link, watch only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveAsk {
    pub peer_name: String,
}

#[derive(Default)]
struct UiStub {
    card: bool,
    opened_ms: u32,
    peers_at_open: usize,
    saw_code: bool,
    locked_until: Option<u32>,
    push: Option<PushOffer>,
    live: Option<LiveAsk>,
    #[cfg(feature = "sim")]
    sim: SimNapture,
}

static UI_STUB: Mutex<Option<UiStub>> = Mutex::new(None);

fn ui_stub<R>(f: impl FnOnce(&mut UiStub) -> R) -> R {
    let mut guard = UI_STUB.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(UiStub::default))
}

/// Opens the pairing card: from now until it closes, a computer's begin is taken (and refused otherwise).
pub fn pair_card_open(now: u32) -> PairCard {
    ensure_loaded();
    let peers = with_state(|s| {
        s.pending = None;
        s.peers.len()
    });
    ui_stub(|u| {
        u.card = true;
        u.opened_ms = now;
        u.peers_at_open = peers;
        u.saw_code = false;
        u.locked_until = None;
    });
    pair_card_state(now)
}

/// The pairing card's state now.
pub fn pair_card_state(now: u32) -> PairCard {
    let (pending, peers, newest) = with_state(|s| {
        let pending = s.pending.as_ref().map(|p| (p.code.clone(), p.expires));
        (pending, s.peers.len(), s.peers.last().map(|p| p.name.clone()))
    });
    let phase = ui_stub(|u| {
        if !u.card {
            return PairPhase::Ended;
        }
        if let Some(until) = u.locked_until {
            if until.wrapping_sub(now) as i32 > 0 {
                return PairPhase::Locked { until };
            }
            u.locked_until = None;
            u.saw_code = false;
        }
        if peers > u.peers_at_open {
            return PairPhase::Paired { name: newest.unwrap_or_default() };
        }
        match pending {
            Some((_, expires)) if now_s() > expires => PairPhase::Ended,
            Some((code, _)) => {
                u.saw_code = true;
                let mut digits = [0u8; 6];
                for (d, c) in digits.iter_mut().zip(code.bytes()) {
                    *d = c;
                }
                PairPhase::Code { code: digits }
            }
            // (the code went with no pairing: nebuff's pair_finish drops it after too many wrong codes)
            None if u.saw_code => {
                let until = now.wrapping_add(60_000);
                u.locked_until = Some(until);
                PairPhase::Locked { until }
            }
            None if now.wrapping_sub(u.opened_ms) > 300_000 => PairPhase::Ended,
            None => PairPhase::Waiting,
        }
    });
    PairCard { phase }
}

/// Closes the pairing card: a pairing under way ends, and begins are refused again.
pub fn pair_card_close() {
    with_state(|s| s.pending = None);
    ui_stub(|u| {
        u.card = false;
        u.saw_code = false;
        u.locked_until = None;
    });
}

/// The paired computers.
pub fn peers() -> Vec<PeerInfo> {
    ensure_loaded();
    with_state(|s| {
        s.peers
            .iter()
            .map(|p| PeerInfo { id: PeerId(p.id.clone()), name: p.name.clone(), paired_at: 0, last_seen: 0 })
            .collect()
    })
}

/// Forgets one paired computer; false when there is no such computer.
pub fn forget(id: &PeerId) -> bool {
    ensure_loaded();
    if !with_state(|s| s.peers.iter().any(|p| p.id == id.0)) {
        return false;
    }
    unlink(&id.0);
    true
}

/// Forgets every paired computer.
pub fn forget_all() -> bool {
    for p in peers() {
        unlink(&p.id.0);
    }
    true
}

/// The PDF waiting for the user's yes, if any.
pub fn push_pending() -> Option<PushOffer> {
    ui_stub(|u| u.push.clone())
}

/// The user's answer to the PDF waiting: yes imports it, no deletes it.
pub fn push_answer(accept: bool) {
    ui_stub(|u| {
        if u.push.take().is_some() {
            #[cfg(feature = "sim")]
            u.sim.answers.push(if accept { "pdf yes" } else { "pdf no" });
        }
    });
    let _ = accept;
}

/// A computer's ask to watch the screen, waiting for the user's answer, if any.
pub fn live_pending() -> Option<LiveAsk> {
    ui_stub(|u| u.live.clone())
}

/// The user's answer to the ask to watch: allow starts Live view for that computer (watch only).
pub fn live_answer(allow: bool) {
    ui_stub(|u| {
        if u.live.take().is_some() {
            #[cfg(feature = "sim")]
            u.sim.answers.push(if allow { "live yes" } else { "live no" });
        }
    });
    let _ = allow;
}

/// The name the link announces and answers with: the device's own (library.rs `device_name`), at most 64
/// characters, with no control character and no quote.
pub fn set_device_name(name: &str) {
    let clean: String =
        name.chars().filter(|c| !c.is_control() && *c != '"' && *c != '\\').take(64).collect::<String>().trim().to_string();
    if clean.is_empty() {
        return;
    }
    ensure_loaded();
    with_state(|s| {
        if s.name != clean {
            s.name = clean;
            save_locked(s);
        }
    });
}

/// The name the link announces now.
pub fn device_name_now() -> String {
    ensure_loaded();
    with_state(|s| s.name.clone())
}

/// The scenarios' Napture (sim builds): what a computer does, said by the script's `link` lines.
#[cfg(feature = "sim")]
#[derive(Default)]
struct SimNapture {
    session: String,
    name: String,
    /// what each begin got: "ok" or "refused"
    begins: Vec<&'static str>,
    /// the user's answers, in order ("pdf yes", "live no", ...)
    answers: Vec<&'static str>,
}

/// A computer's id, made from its name: two names are two computers.
#[cfg(feature = "sim")]
fn sim_id(name: &str) -> String {
    hex(&crate::sha256::sha256(name.as_bytes())[..8])
}

#[cfg(feature = "sim")]
fn sim_pub() -> String {
    let secret = [7u8; 32];
    x25519_public(&secret).map(|p| base64(&spki_wrap(&p))).unwrap_or_default()
}

/// A script's `link VERB ARGS` line (docs/SIM.md): `begin NAME` (a computer asks to pair: taken only while the card
/// is open), `code right` / `code wrong` (it types the code shown, or another), `peer NAME` (a computer paired
/// already), `pdf SIZE NAME` (it sent a PDF), `live` (it asks to watch). False for a line it does not know.
#[cfg(feature = "sim")]
pub fn sim_link(verb: &str, rest: &str) -> bool {
    let rest = rest.trim();
    match verb {
        "begin" | "peer" => {
            let name = if rest.is_empty() { "Napture" } else { rest };
            let now = now_ms();
            let open = ui_stub(|u| u.card && u.locked_until.is_none_or(|t| t.wrapping_sub(now) as i32 <= 0));
            if verb == "begin" && !open {
                ui_stub(|u| u.sim.begins.push("refused"));
                return true;
            }
            let Some(session) = pair_begin(&sim_id(name), name, &sim_pub()) else { return false };
            ui_stub(|u| {
                u.sim.begins.push("ok");
                u.sim.session = session.clone();
                u.sim.name = name.to_string();
            });
            if verb == "peer" {
                let code = with_state(|s| s.pending.as_ref().map(|p| p.code.clone())).unwrap_or_default();
                let ok = pair_finish(&session, &code, &sim_id(name), name, &sim_pub()).is_some();
                ui_stub(|u| u.peers_at_open += 1);
                return ok;
            }
            true
        }
        "code" => {
            let (session, name) = ui_stub(|u| (u.sim.session.clone(), u.sim.name.clone()));
            let Some(code) = with_state(|s| s.pending.as_ref().map(|p| p.code.clone())) else { return true };
            let typed = match rest {
                "right" => code,
                "wrong" => format!("{:06}", (code.parse::<u32>().unwrap_or(0) + 1) % 1_000_000),
                _ => return false,
            };
            let _ = pair_finish(&session, &typed, &sim_id(&name), &name, &sim_pub());
            true
        }
        "pdf" => {
            let (size, name) = rest.split_once(' ').unwrap_or((rest, ""));
            let Ok(size) = size.parse::<u64>() else { return false };
            let peer_name = peers().first().map_or_else(|| "Napture".to_string(), |p| p.name.clone());
            ui_stub(|u| u.push = Some(PushOffer { name: name.to_string(), size, peer_name }));
            true
        }
        "live" => {
            let peer_name = peers().first().map_or_else(|| "Napture".to_string(), |p| p.name.clone());
            ui_stub(|u| u.live = Some(LiveAsk { peer_name }));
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
        "begins" => Some(ui_stub(|u| u.sim.begins.join("|"))),
        "answers" => Some(ui_stub(|u| u.sim.answers.join("|"))),
        "peers" => Some(peers().iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join("|")),
        "name" => Some(device_name_now()),
        _ => None,
    }
}
// ===================================== end of MERGE-ME (UI lane) ==========================================
