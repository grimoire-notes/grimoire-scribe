//! pair.h: a short, one-use invitation exchanges a code or QR token for a browser session.
//! Live view's sessions are memory only: stopping Live view revokes them. Share's paired browsers (issue #422) are
//! kept in a file (share-browsers.ini, httpd.rs) as digests of their tokens, never the tokens, so a browser stays
//! paired across visits and restarts until it goes unused for PAIR_BROWSER_IDLE_S or Settings forgets them all.
//! Every session is bound to the IPv4 address it paired from: its cookie from another address is no session.
//! Times are monotonic seconds (`now`) and, for the paired browsers, unix seconds (`wall`), both supplied by the
//! caller. Nothing here logs a credential.

use crate::prelude::*;
use crate::sha256::{hex32, sha256, unhex32};
use std::cell::RefCell;

pub const PAIR_LIVE: u32 = 1;
/// Share over Wi-Fi: its pages, downloads, studio and uploads
pub const PAIR_SEND: u32 = 2;
pub const PAIR_OK: i32 = 0;
pub const PAIR_WRONG: i32 = -1;
pub const PAIR_LOCKED: i32 = -2;
pub const PAIR_NO_ENTROPY: i32 = -3;
/// this address gave a wrong credential moments ago: it waits (pair_wait_s) before another is looked at
pub const PAIR_WAIT: i32 = -4;
/// Live view's session cookie
pub const PAIR_COOKIE_NAME: &str = "grimoire_session";
/// Share's paired-browser cookie (a name of its own, so pairing for one never replaces the other's)
pub const PAIR_SHARE_COOKIE_NAME: &str = "grimoire_share";
pub const PAIR_TOKEN_LEN: usize = 32;
pub const PAIR_SESSIONS: usize = 4;
/// Share's paired browsers: a ninth replaces the one unused longest
pub const PAIR_BROWSERS: usize = 8;
pub const PAIR_LIFETIME_S: i64 = 300;
pub const PAIR_LOCK_S: i64 = 30;
/// A paired browser unused this long (unix seconds) must pair again.
pub const PAIR_BROWSER_IDLE_S: i64 = 30 * 24 * 3600;
/// The longest an address waits after wrong credentials (2, 4, 8 ... seconds, then this).
pub const PAIR_WAIT_MAX_S: i64 = 60;
/// Addresses whose wrong credentials are remembered; a new one replaces the one seen longest ago.
const PEERS: usize = 16;
/// How stale a paired browser's last use may get before it is written back (it is shown in Settings by day).
const SEEN_STEP_S: i64 = 3600;

// pair.c: invitations and browser sessions. The HTTP parent owns this state, before any fork.
/// One of Live view's sessions: the digest of its token, its scopes, and the address it paired from.
#[derive(Clone, Copy, Default)]
struct Session {
    digest: [u8; 32],
    scopes: u32,
    peer: u32,
}

/// One of Share's paired browsers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairBrowser {
    digest: [u8; 32],
    /// the IPv4 address it paired from (host order)
    pub peer: u32,
    /// when it paired and when it was last seen, unix seconds
    pub paired: i64,
    pub seen: i64,
}

/// What a wrong credential from one address costs it.
#[derive(Clone, Copy, Default)]
struct Peer {
    addr: u32,
    misses: u32,
    until: i64,
    used: i64,
    known: bool,
}

#[derive(Clone)]
struct State {
    scopes: u32,
    misses: u32,
    next: u32,
    issued: i64,
    expires: i64,
    locked_until: i64,
    code: [u8; 7],
    qr: [u8; PAIR_TOKEN_LEN + 1],
    sessions: [Session; PAIR_SESSIONS],
    browsers: Vec<PairBrowser>,
    peers: [Peer; PEERS],
    /// the browsers changed since they were last written
    dirty: bool,
}

impl Default for State {
    fn default() -> State {
        State {
            scopes: 0,
            misses: 0,
            next: 0,
            issued: 0,
            expires: 0,
            locked_until: 0,
            code: [0; 7],
            qr: [0; PAIR_TOKEN_LEN + 1],
            sessions: [Session::default(); PAIR_SESSIONS],
            browsers: Vec::new(),
            peers: [Peer::default(); PEERS],
            dirty: false,
        }
    }
}

thread_local! {
    static S: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    S.with(|s| f(&mut s.borrow_mut()))
}

/// Fills out from /dev/urandom (util::random_fill); false if it cannot (nothing is used then).
fn random_bytes(out: &mut [u8]) -> bool {
    crate::util::random_fill(out)
}

fn random_token(out: &mut [u8; PAIR_TOKEN_LEN + 1]) -> bool {
    let mut bytes = [0u8; 16];
    if !random_bytes(&mut bytes) {
        return false;
    }
    let hex = b"0123456789abcdef";
    for i in 0..16 {
        out[i * 2] = hex[(bytes[i] >> 4) as usize];
        out[i * 2 + 1] = hex[(bytes[i] & 15) as usize];
    }
    out[PAIR_TOKEN_LEN] = 0;
    true
}

/// strnlen(s, max) of a Rust string (a C string ends at its first NUL).
fn strnlen(s: &[u8], max: usize) -> usize {
    s.iter().take(max).position(|&b| b == 0).unwrap_or(s.len().min(max))
}

fn token_ok(s: &[u8]) -> bool {
    if strnlen(s, PAIR_TOKEN_LEN + 1) != PAIR_TOKEN_LEN {
        return false;
    }
    s[..PAIR_TOKEN_LEN].iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

/// Constant time: every one of the n bytes is looked at, whatever the first difference.
fn equal(a: &[u8], b: &[u8], n: usize) -> bool {
    let mut difference: u32 = 0;
    for i in 0..n {
        difference = std::hint::black_box(difference | (a[i] ^ b[i]) as u32);
    }
    difference == 0
}

fn begin(s: &mut State, scopes: u32, now: i64) -> i32 {
    let old = s.code;
    s.scopes = 0;
    s.code[0] = 0;
    s.qr[0] = 0;
    if scopes == 0 || (scopes & !(PAIR_LIVE | PAIR_SEND)) != 0 || !(0..=i64::MAX - PAIR_LIFETIME_S).contains(&now) {
        return -1;
    }
    let mut qr = [0u8; PAIR_TOKEN_LEN + 1];
    let mut code;
    if !random_token(&mut qr) {
        return -1;
    }
    // Rejection sampling gives each of the million codes the same chance.
    loop {
        let mut value;
        loop {
            let mut b = [0u8; 4];
            if !random_bytes(&mut b) {
                return -1;
            }
            value = u32::from_ne_bytes(b);
            if value < u32::MAX - u32::MAX % 1000000 {
                break;
            }
        }
        code = [0u8; 7];
        let digits = cformat!("%06u", value % 1000000);
        code[..6].copy_from_slice(digits.as_bytes());
        if code != old {
            break; // rotation must really change the code
        }
    }
    s.code = code;
    s.qr = qr;
    s.scopes = scopes;
    s.issued = now;
    s.expires = now + PAIR_LIFETIME_S;
    0
}

/// Returns 0, or -1 if the scopes/time are invalid or secure randomness is unavailable.
/// Existing sessions survive a new invitation. A new invitation does not clear a lockout.
pub fn pair_begin(scopes: u32, now: i64) -> i32 {
    with(|s| begin(s, scopes, now))
}

/// six digits, or "" when no invitation is active
pub fn pair_code() -> String {
    with(|s| if s.scopes != 0 { text(&s.code) } else { String::new() })
}

/// 128 random bits as lowercase hex, or ""
pub fn pair_qr_token() -> String {
    with(|s| if s.scopes != 0 { text(&s.qr) } else { String::new() })
}

/// The scopes the invitation shown pairs for (0 when none is).
pub fn pair_scopes() -> u32 {
    with(|s| s.scopes)
}

/// A C string in a buffer, as a String (the codes and tokens are ASCII).
fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).into_owned()
}

/// The entry of `addr` among the addresses that gave wrong credentials, made (in place of the one seen longest
/// ago) when `make`.
fn peer_slot(s: &mut State, addr: u32, now: i64, make: bool) -> Option<usize> {
    if let Some(i) = s.peers.iter().position(|p| p.known && p.addr == addr) {
        return Some(i);
    }
    if !make {
        return None;
    }
    let i = (0..PEERS).min_by_key(|&i| if s.peers[i].known { s.peers[i].used } else { i64::MIN }).unwrap_or(0);
    s.peers[i] = Peer { addr, misses: 0, until: 0, used: now, known: true };
    Some(i)
}

/// How long `peer` must still wait before a credential from it is looked at (0: it may try now).
pub fn pair_wait_s(peer: u32, now: i64) -> i64 {
    with(|s| peer_slot(s, peer, now, false).map_or(0, |i| (s.peers[i].until - now).max(0)))
}

/// A wrong credential from `peer`: it waits 2 s, then 4, 8 ... up to PAIR_WAIT_MAX_S, the count starting again once
/// it has kept quiet for a while.
fn peer_miss(s: &mut State, peer: u32, now: i64) {
    let Some(i) = peer_slot(s, peer, now, true) else { return };
    let p = &mut s.peers[i];
    if now > p.until + PAIR_LIFETIME_S {
        p.misses = 0;
    }
    p.misses = p.misses.saturating_add(1);
    p.until = now + (1i64 << p.misses.min(6)).min(PAIR_WAIT_MAX_S);
    p.used = now;
}

/// Trades a credential for a session of scope `want` (PAIR_LIVE or PAIR_SEND), bound to `peer`, the IPv4 address
/// the request came from. Single use; tok (the session's token, for its cookie) is empty on failure.
///
/// The rules, in order: an address that gave a wrong credential moments ago waits (PAIR_WAIT, nothing looked at);
/// after five misses (from any address) the six-digit code is locked for PAIR_LOCK_S and a new invitation made
/// (PAIR_LOCKED; the QR code's 128-bit token is not locked out, so a phone can still pair by it while the code
/// waits); an invitation runs out after PAIR_LIFETIME_S. A Share session (PAIR_SEND) is a paired browser, kept
/// (`wall`: unix seconds); a ninth replaces the one unused longest. A Live session replaces the oldest of four.
pub fn pair_redeem(credential: &str, want: u32, peer: u32, now: i64, wall: i64, tok: &mut String /* PAIR_TOKEN_LEN chars */) -> i32 {
    tok.clear();
    with(|s| {
        if !(0..=i64::MAX - PAIR_LIFETIME_S).contains(&now) || (want != PAIR_LIVE && want != PAIR_SEND) {
            return PAIR_WRONG;
        }
        if peer_slot(s, peer, now, false).is_some_and(|i| now < s.peers[i].until) {
            return PAIR_WAIT;
        }
        let c = credential.as_bytes();
        let n = strnlen(c, PAIR_TOKEN_LEN + 1);
        if n == 6 && now < s.locked_until {
            return PAIR_LOCKED;
        }
        let live = s.scopes & want != 0 && now >= s.issued && now < s.expires;
        let matches = live
            && if n == 6 {
                equal(c, &s.code, 6)
            } else {
                n == PAIR_TOKEN_LEN && equal(c, &s.qr, PAIR_TOKEN_LEN)
            };
        if !matches {
            peer_miss(s, peer, now);
            if !live {
                return PAIR_WRONG;
            }
            s.misses += 1;
            if s.misses >= 5 {
                let scopes = s.scopes;
                s.locked_until = now + PAIR_LOCK_S;
                s.misses = 0;
                if begin(s, scopes, now) != 0 {
                    return PAIR_NO_ENTROPY;
                }
                return PAIR_LOCKED;
            }
            return PAIR_WRONG;
        }
        let mut t = [0u8; PAIR_TOKEN_LEN + 1];
        if !random_token(&mut t) {
            return PAIR_NO_ENTROPY;
        }
        *tok = text(&t);
        let digest = sha256(&t[..PAIR_TOKEN_LEN]);
        if want == PAIR_SEND {
            if s.browsers.len() >= PAIR_BROWSERS {
                if let Some(old) = (0..s.browsers.len()).min_by_key(|&i| s.browsers[i].seen) {
                    s.browsers.remove(old);
                }
            }
            s.browsers.push(PairBrowser { digest, peer, paired: wall, seen: wall });
            s.dirty = true;
        } else {
            let i = (s.next % PAIR_SESSIONS as u32) as usize;
            s.next = s.next.wrapping_add(1);
            s.sessions[i] = Session { digest, scopes: want, peer };
        }
        if let Some(i) = peer_slot(s, peer, now, false) {
            s.peers[i] = Peer::default();
        }
        s.scopes = 0;
        s.misses = 0;
        s.code[0] = 0;
        s.qr[0] = 0;
        PAIR_OK
    })
}

/// A session for a computer the link has already authenticated (its signature says who it is):
/// the same token redeeming a code would give, bound to the address it came from, and the
/// invitation is left alone. The oldest session goes when all four are taken, as a redemption's does.
pub fn pair_open(scopes: u32, peer: u32, now: i64, tok: &mut String /* PAIR_TOKEN_LEN chars */) -> i32 {
    tok.clear();
    if scopes == 0 || (scopes & !(PAIR_LIVE | PAIR_SEND)) != 0 || !(0..=i64::MAX - PAIR_LIFETIME_S).contains(&now) {
        return PAIR_WRONG;
    }
    with(|s| {
        let mut t = [0u8; PAIR_TOKEN_LEN + 1];
        if !random_token(&mut t) {
            return PAIR_NO_ENTROPY;
        }
        *tok = text(&t);
        let digest = sha256(&t[..PAIR_TOKEN_LEN]);
        let i = (s.next % PAIR_SESSIONS as u32) as usize;
        s.next = s.next.wrapping_add(1);
        s.sessions[i] = Session { digest, scopes, peer };
        PAIR_OK
    })
}

/// The value of cookie `name` in a Cookie header's value: None when it is absent, Some(None) when it is there twice
/// or is not a token (ambiguous or malformed: no session at all), Some(Some(token)) else.
fn cookie_token<'a>(cookie: &'a [u8], name: &str) -> Option<Option<&'a [u8]>> {
    let key = name.as_bytes();
    let keylen = key.len();
    let mut token: Option<Option<&[u8]>> = None;
    let mut p = 0usize;
    while p < cookie.len() {
        while p < cookie.len() && (cookie[p] == b' ' || cookie[p] == b'\t' || cookie[p] == b';') {
            p += 1;
        }
        let mut end = cookie[p..].iter().position(|&b| b == b';').map_or(cookie.len(), |x| p + x);
        let eq = cookie[p..end].iter().position(|&b| b == b'=').map(|x| p + x);
        if let Some(eq) = eq {
            if eq - p == keylen && &cookie[p..p + keylen] == key {
                while end > eq + 1 && (cookie[end - 1] == b' ' || cookie[end - 1] == b'\t') {
                    end -= 1;
                }
                let value = &cookie[eq + 1..end];
                token = Some(if token.is_some() || !token_ok(value) { None } else { Some(value) });
            }
        }
        match cookie[p..].iter().position(|&b| b == b';') {
            Some(x) => p += x + 1,
            None => break,
        }
    }
    token
}

/// The scopes of a Cookie header's value (not a whole header line), for a request from `peer` (None: from any
/// address, the revocation check of a session already admitted). A duplicate or malformed session cookie is no
/// session. Comparisons inspect every digest byte. `wall` (unix seconds) retires paired browsers unused for
/// PAIR_BROWSER_IDLE_S, and a browser seen from its own address is marked seen.
fn scopes_of(cookie: &str, peer: Option<u32>, wall: i64) -> u32 {
    let cookie = cookie.as_bytes();
    let cookie = &cookie[..cookie.iter().position(|&b| b == 0).unwrap_or(cookie.len())];
    if cookie.len() > 4096 || cookie.iter().any(|&b| b == b'\r' || b == b'\n') {
        return 0;
    }
    let live = cookie_token(cookie, PAIR_COOKIE_NAME).flatten().map(sha256);
    let share = cookie_token(cookie, PAIR_SHARE_COOKIE_NAME).flatten().map(sha256);
    let from = |p: u32| peer.is_none_or(|q| q == p);
    with(|s| {
        let mut scopes = 0u32;
        if let Some(d) = live {
            for i in 0..PAIR_SESSIONS {
                let ok = equal(&d, &s.sessions[i].digest, 32) && s.sessions[i].scopes != 0 && from(s.sessions[i].peer);
                scopes |= s.sessions[i].scopes * ok as u32;
            }
        }
        if let Some(d) = share {
            for b in s.browsers.iter_mut() {
                let fresh = wall - b.seen <= PAIR_BROWSER_IDLE_S;
                if equal(&d, &b.digest, 32) && fresh && from(b.peer) {
                    scopes |= PAIR_SEND;
                    if peer.is_some() && wall - b.seen >= SEEN_STEP_S {
                        b.seen = wall;
                        s.dirty = true;
                    }
                }
            }
        }
        scopes
    })
}

/// The scopes of a request's Cookie header value from `peer`: a session counts only from the address it paired
/// from.
pub fn pair_session(cookie: &str, peer: u32, wall: i64) -> u32 {
    scopes_of(cookie, Some(peer), wall)
}

/// The scopes a Cookie header value still holds from any address: Live view's keys check a session they already
/// admitted (pair_session at the request) has not been revoked since.
pub fn pair_cookie_scopes(cookie: &str) -> u32 {
    scopes_of(cookie, None, crate::util::wall_time())
}

fn cookie_header(name: &str, tok: &str, more: &str, out: &mut String, cap: usize) -> i32 {
    if cap == 0 {
        return -1;
    }
    out.clear();
    if !token_ok(tok.as_bytes()) {
        return -1;
    }
    let n = csnprintf!(out, cap, "%s=%s; HttpOnly; SameSite=Strict; Path=/%s", name, tok, more);
    if n < 0 || n as usize >= cap {
        out.clear();
        return -1;
    }
    0
}

/// A complete Set-Cookie value for a Live view session: HttpOnly; SameSite=Strict; Path=/, gone with the browser.
pub fn pair_cookie_header(tok: &str, out: &mut String, cap: usize) -> i32 {
    cookie_header(PAIR_COOKIE_NAME, tok, "", out, cap)
}

/// The same for a paired Share browser, which the browser keeps a year (the Kindle retires it sooner when it goes
/// unused: PAIR_BROWSER_IDLE_S).
pub fn pair_share_cookie_header(tok: &str, out: &mut String, cap: usize) -> i32 {
    cookie_header(PAIR_SHARE_COOKIE_NAME, tok, "; Max-Age=31536000", out, cap)
}

/// Revokes the sessions of `scopes` (the invitation too, when it is for them alone). PAIR_SEND forgets every paired
/// browser.
pub fn pair_forget(scopes: u32) {
    with(|s| {
        s.scopes &= !scopes;
        if s.scopes == 0 {
            s.code[0] = 0;
            s.qr[0] = 0;
        }
        for i in 0..PAIR_SESSIONS {
            s.sessions[i].scopes &= !scopes;
            if s.sessions[i].scopes == 0 {
                s.sessions[i] = Session::default();
            }
        }
        if scopes & PAIR_SEND != 0 && !s.browsers.is_empty() {
            s.browsers.clear();
            s.dirty = true;
        }
    })
}

/// Drops the invitation shown (the pairing card closed), keeping the sessions and any lockout.
pub fn pair_forget_invitation() {
    with(|s| {
        s.scopes = 0;
        s.misses = 0;
        s.code[0] = 0;
        s.qr[0] = 0;
    })
}

pub fn pair_reset() {
    with(|s| *s = State::default())
}

// ---- Share's paired browsers, kept ----

/// The paired browsers, oldest pairing first (Settings > Share over Wi-Fi lists them).
pub fn pair_browsers() -> Vec<PairBrowser> {
    with(|s| {
        let mut v = s.browsers.clone();
        v.sort_by_key(|b| b.paired);
        v
    })
}

/// Whether the browsers changed since pair_browsers_text last wrote them out.
pub fn pair_browsers_dirty() -> bool {
    with(|s| s.dirty)
}

const BROWSERS_HEAD: &str = "# Grimoire: the browsers paired with Share over Wi-Fi (Settings > Share over Wi-Fi forgets them).\n\
# A digest of each browser's cookie, never the cookie; the address it paired from; when it paired; when it was last seen.\n";

/// The paired browsers as the file holds them, one line each; marks them written.
pub fn pair_browsers_text() -> String {
    with(|s| {
        s.dirty = false;
        let mut out = String::from(BROWSERS_HEAD);
        for b in &s.browsers {
            let ip = std::net::Ipv4Addr::from(b.peer);
            out.push_str(&format!("browser {} {ip} {} {}\n", hex32(&b.digest), b.paired, b.seen));
        }
        out
    })
}

/// The paired browsers from the file's text: a line that is not one (a digest, an address, two times) is left out,
/// and so is a browser unused for PAIR_BROWSER_IDLE_S at `wall`; at most PAIR_BROWSERS, the most recently seen.
pub fn pair_browsers_parse(text: &str, wall: i64) {
    let mut found: Vec<PairBrowser> = Vec::new();
    for line in text.lines() {
        let mut w = line.split_ascii_whitespace();
        let (Some("browser"), Some(d), Some(ip), Some(p), Some(seen), None) = (w.next(), w.next(), w.next(), w.next(), w.next(), w.next()) else {
            continue;
        };
        let (Some(digest), Ok(ip), Ok(paired), Ok(seen)) = (unhex32(d), ip.parse::<std::net::Ipv4Addr>(), p.parse::<i64>(), seen.parse::<i64>()) else {
            continue;
        };
        if wall - seen > PAIR_BROWSER_IDLE_S || found.iter().any(|b| b.digest == digest) {
            continue;
        }
        found.push(PairBrowser { digest, peer: u32::from(ip), paired, seen });
    }
    found.sort_by_key(|b| std::cmp::Reverse(b.seen));
    found.truncate(PAIR_BROWSERS);
    with(|s| {
        s.browsers = found;
        s.dirty = false;
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // A session the link opens for its own page needs no code, belongs to the address that asked,
    // and holds its scope until the activity stops (or the server does).
    #[test]
    fn the_link_opens_a_session_without_a_code() {
        pair_reset();
        let mut tok = String::new();
        let (mine, other) = (0x0a00_0002, 0x0a00_0003);
        assert_eq!(pair_open(PAIR_LIVE, mine, 0, &mut tok), PAIR_OK);
        assert!(token_ok(tok.as_bytes()), "{tok:?}");
        let cookie = format!("{PAIR_COOKIE_NAME}={tok}");
        assert_eq!(pair_session(&cookie, mine, 100), PAIR_LIVE);
        assert_eq!(pair_session(&cookie, other, 100), 0, "another address has no session");
        // The invitation the Share screen shows is untouched: the two live side by side.
        assert_eq!(pair_open(0, mine, 0, &mut tok), PAIR_WRONG);
        pair_forget(PAIR_LIVE);
        assert_eq!(pair_cookie_scopes(&cookie), 0);
        pair_reset();
    }

    // An invitation draws its code and QR token from the system's generator, and a new one rotates the
    // code.
    #[test]
    fn an_invitation_draws_from_the_system() {
        pair_reset();
        assert_eq!(pair_begin(PAIR_LIVE, 0), PAIR_OK);
        let (code, qr) = (pair_code(), pair_qr_token());
        assert!(code.len() == 6 && code.bytes().all(|c| c.is_ascii_digit()), "{code:?}");
        assert!(qr.len() == PAIR_TOKEN_LEN && token_ok(qr.as_bytes()), "{qr:?}");
        assert_eq!(pair_begin(PAIR_LIVE | PAIR_SEND, 1), PAIR_OK);
        assert_ne!(pair_code(), code);
        assert_ne!(pair_qr_token(), qr);
        let mut tok = String::new();
        assert_eq!(pair_redeem(&pair_code(), PAIR_LIVE, 1, 2, 100, &mut tok), PAIR_OK);
        assert!(token_ok(tok.as_bytes()), "{tok:?}");
        pair_reset();
    }

    // A wrong credential costs its address time, more for each one, and nothing is looked at meanwhile.
    #[test]
    fn a_wrong_code_costs_its_address_time() {
        pair_reset();
        assert_eq!(pair_begin(PAIR_SEND, 100), PAIR_OK);
        let mut tok = String::new();
        let (a, b) = (0x0a00_0001, 0x0a00_0002);
        assert_eq!(pair_redeem("000000x", PAIR_SEND, a, 100, 0, &mut tok), PAIR_WRONG);
        assert_eq!(pair_wait_s(a, 100), 2);
        // the right code from the address that must wait: not looked at
        assert_eq!(pair_redeem(&pair_code(), PAIR_SEND, a, 101, 0, &mut tok), PAIR_WAIT);
        assert_eq!(pair_wait_s(b, 101), 0, "another address is not held up");
        assert_eq!(pair_redeem("bad", PAIR_SEND, a, 102, 0, &mut tok), PAIR_WRONG);
        assert_eq!(pair_wait_s(a, 102), 4);
        assert_eq!(pair_redeem("bad", PAIR_SEND, a, 106, 0, &mut tok), PAIR_WRONG);
        assert_eq!(pair_wait_s(a, 106), 8);
        // a pairing from it forgets what it cost
        assert_eq!(pair_redeem(&pair_code(), PAIR_SEND, a, 114, 0, &mut tok), PAIR_OK);
        assert_eq!(pair_wait_s(a, 114), 0);
        pair_reset();
    }
}
