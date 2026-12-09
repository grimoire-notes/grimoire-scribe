//! Reproduces docs/link-protocol/vectors.json with the crates LINK-PROTOCOL.md names for the Kindle side.
//!
//!   cargo run --locked --release -- check ../vectors.json     every derived value, recomputed and compared
//!   cargo run --locked --release -- generate > ../vectors.json the file, from the fixed inputs below
//!
//! The protocol's own code is in `proto`: each function is one formula of LINK-PROTOCOL.md, and the names
//! follow its notation. Nothing here is a primitive of its own: SHA-256, HMAC, HKDF, X25519 and
//! ChaCha20-Poly1305 are the crates'. (The JSON reader is a small one, so that the lock holds only the crates
//! under test.)

use std::fmt::Write as _;
use std::process::ExitCode;

mod proto {
    use chacha20poly1305::aead::AeadInOut;
    use chacha20poly1305::{ChaCha20Poly1305, KeyInit};
    use hkdf::Hkdf;
    use hmac::{Hmac, Mac};
    use sha2::{Digest, Sha256};
    use subtle::ConstantTimeEq;

    pub const VERSION: u8 = 1;
    pub const L_COMMIT: &[u8] = b"grimoire-link/1 commit";
    pub const L_PAIR: &[u8] = b"grimoire-link/1 pair";
    pub const L_NUMBER: &[u8] = b"grimoire-link/1 number";
    pub const L_PAIR_CONFIRM_KEY: &[u8] = b"grimoire-link/1 pair confirm key";
    pub const L_LINK_KEY: &[u8] = b"grimoire-link/1 link key";
    pub const L_PEER_ID: &[u8] = b"grimoire-link/1 peer id";
    pub const L_COMPUTER_CONFIRMS: &[u8] = b"grimoire-link/1 computer confirms";
    pub const L_KINDLE_CONFIRMS: &[u8] = b"grimoire-link/1 kindle confirms";
    pub const L_SESSION: &[u8] = b"grimoire-link/1 session";
    pub const L_SESSION_ID: &[u8] = b"grimoire-link/1 session id";
    pub const L_C2K: &[u8] = b"grimoire-link/1 computer to kindle";
    pub const L_K2C: &[u8] = b"grimoire-link/1 kindle to computer";
    pub const L_SESSION_CONFIRM_KEY: &[u8] = b"grimoire-link/1 session confirm key";
    pub const L_KINDLE_SESSION: &[u8] = b"grimoire-link/1 kindle session";
    pub const L_COMPUTER_SESSION: &[u8] = b"grimoire-link/1 computer session";
    pub const L_RECORD: &[u8] = b"grimoire-link/1 record";
    pub const L_FIND_KEY: &[u8] = b"grimoire-link/1 find key";
    pub const L_FIND: &[u8] = b"grimoire-link/1 find";
    pub const L_HERE: &[u8] = b"grimoire-link/1 here";

    pub const DIR_C2K: u8 = 1;
    pub const DIR_K2C: u8 = 2;
    pub const RECORD_MAX: usize = 65536;
    pub const TAG: usize = 16;

    pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
        let mut h = Sha256::new();
        for p in parts {
            h.update(p);
        }
        h.finalize().into()
    }

    pub fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
        let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
        for p in parts {
            m.update(p);
        }
        m.finalize().into_bytes().into()
    }

    /// HKDF-SHA256 (RFC 5869): Extract with `salt`, then Expand with `info` to `len` bytes.
    pub fn hkdf(ikm: &[u8], salt: &[u8], info: &[u8], len: usize) -> Vec<u8> {
        let mut out = vec![0u8; len];
        Hkdf::<Sha256>::new(Some(salt), ikm).expand(info, &mut out).expect("len <= 255 * 32");
        out
    }

    pub fn x25519_public(secret: &[u8; 32]) -> [u8; 32] {
        x25519_dalek::x25519(*secret, x25519_dalek::X25519_BASEPOINT_BYTES)
    }

    /// X25519, refusing the all-zero result (a low-order public key): None then.
    pub fn x25519(secret: &[u8; 32], public: &[u8; 32]) -> Option<[u8; 32]> {
        let shared = x25519_dalek::x25519(*secret, *public);
        if bool::from(shared.ct_eq(&[0u8; 32])) {
            return None;
        }
        Some(shared)
    }

    /// Equality that takes the same time wherever the inputs differ.
    pub fn same(a: &[u8], b: &[u8]) -> bool {
        a.len() == b.len() && bool::from(a.ct_eq(b))
    }

    /// lp(x) = u16be(len(x)) || x
    pub fn lp(out: &mut Vec<u8>, x: &[u8]) {
        assert!(x.len() <= 0xffff);
        out.extend_from_slice(&(x.len() as u16).to_be_bytes());
        out.extend_from_slice(x);
    }

    pub struct PairInputs<'a> {
        pub id_k: &'a [u8],
        pub name_k: &'a [u8],
        pub id_c: &'a [u8],
        pub name_c: &'a [u8],
        pub pk_k: &'a [u8; 32],
        pub pk_c: &'a [u8; 32],
        pub n_k: &'a [u8; 32],
        pub n_c: &'a [u8; 32],
    }

    /// commit = SHA-256(L_COMMIT || pk_C || N_C)
    pub fn commit(pk_c: &[u8; 32], n_c: &[u8; 32]) -> [u8; 32] {
        sha256(&[L_COMMIT, pk_c, n_c])
    }

    /// T = lp(L_PAIR) || lp(u8 v) || lp(id_K) || lp(name_K) || lp(id_C) || lp(name_C) || lp(pk_K) || lp(pk_C)
    ///     || lp(N_K) || lp(N_C)
    pub fn pair_transcript(i: &PairInputs) -> Vec<u8> {
        let mut t = Vec::new();
        for f in [L_PAIR, &[VERSION][..], i.id_k, i.name_k, i.id_c, i.name_c, i.pk_k, i.pk_c, i.n_k, i.n_c] {
            lp(&mut t, f);
        }
        t
    }

    /// number = u64be(SHA-256(L_NUMBER || th)[0..8]) mod 1 000 000
    pub fn number(th: &[u8; 32]) -> u32 {
        let h = sha256(&[L_NUMBER, th]);
        let mut first = [0u8; 8];
        first.copy_from_slice(&h[..8]);
        (u64::from_be_bytes(first) % 1_000_000) as u32
    }

    pub struct PairKeys {
        pub confirm_key: Vec<u8>,
        pub link_key: Vec<u8>,
        pub peer_id: Vec<u8>,
        pub mac_c: [u8; 32],
        pub mac_k: [u8; 32],
    }

    pub fn pair_keys(dh: &[u8; 32], th: &[u8; 32]) -> PairKeys {
        let confirm_key = hkdf(dh, th, L_PAIR_CONFIRM_KEY, 32);
        let link_key = hkdf(dh, th, L_LINK_KEY, 32);
        let peer_id = hkdf(dh, th, L_PEER_ID, 16);
        let mac_c = hmac(&confirm_key, &[L_COMPUTER_CONFIRMS, th]);
        let mac_k = hmac(&confirm_key, &[L_KINDLE_CONFIRMS, th]);
        PairKeys { confirm_key, link_key, peer_id, mac_c, mac_k }
    }

    /// Ts = lp(L_SESSION) || lp(u8 v) || lp(peer_id) || lp(nc) || lp(ns) || lp(E_C) || lp(E_K)
    pub fn session_transcript(peer_id: &[u8], nc: &[u8], ns: &[u8], e_c: &[u8], e_k: &[u8]) -> Vec<u8> {
        let mut t = Vec::new();
        for f in [L_SESSION, &[VERSION][..], peer_id, nc, ns, e_c, e_k] {
            lp(&mut t, f);
        }
        t
    }

    pub struct SessionKeys {
        pub sid: Vec<u8>,
        pub c2k: Vec<u8>,
        pub k2c: Vec<u8>,
        pub confirm_key: Vec<u8>,
        pub mac_k: [u8; 32],
        pub mac_c: [u8; 32],
    }

    /// IKM_s = LTK || X25519(e_K, E_C): the link key authenticates, the ephemeral exchange keeps a later-read link
    /// key from opening this session.
    pub fn session_ikm(link_key: &[u8], dh_e: &[u8; 32]) -> Vec<u8> {
        [link_key, &dh_e[..]].concat()
    }

    pub fn session_keys(ikm: &[u8], ths: &[u8; 32]) -> SessionKeys {
        let sid = hkdf(ikm, ths, L_SESSION_ID, 16);
        let c2k = hkdf(ikm, ths, L_C2K, 32);
        let k2c = hkdf(ikm, ths, L_K2C, 32);
        let confirm_key = hkdf(ikm, ths, L_SESSION_CONFIRM_KEY, 32);
        let mac_k = hmac(&confirm_key, &[L_KINDLE_SESSION, ths]);
        let mac_c = hmac(&confirm_key, &[L_COMPUTER_SESSION, ths]);
        SessionKeys { sid, c2k, k2c, confirm_key, mac_k, mac_c }
    }

    /// nonce = u8(dir) || u8(last) || 0x00 0x00 || u32be(n) || u32be(i)
    pub fn nonce(dir: u8, last: bool, n: u32, i: u32) -> [u8; 12] {
        let mut out = [0u8; 12];
        out[0] = dir;
        out[1] = last as u8;
        out[4..8].copy_from_slice(&n.to_be_bytes());
        out[8..12].copy_from_slice(&i.to_be_bytes());
        out
    }

    /// aad = lp(L_RECORD) || lp(route)
    pub fn aad(route: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        lp(&mut out, L_RECORD);
        lp(&mut out, route);
        out
    }

    /// One record: u32be(len(c)) || c, where c = ChaCha20-Poly1305(key, nonce, aad, plaintext) with its tag.
    pub fn seal_record(key: &[u8], dir: u8, n: u32, i: u32, last: bool, route: &[u8], plain: &[u8]) -> Vec<u8> {
        assert!(plain.len() <= RECORD_MAX);
        let cipher = ChaCha20Poly1305::new_from_slice(key).expect("a 32-byte key");
        let mut buf = plain.to_vec();
        let tag = cipher
            .encrypt_inout_detached(&nonce(dir, last, n, i).into(), &aad(route), buf.as_mut_slice().into())
            .expect("record within limits");
        let mut out = Vec::with_capacity(4 + buf.len() + TAG);
        out.extend_from_slice(&((buf.len() + TAG) as u32).to_be_bytes());
        out.extend_from_slice(&buf);
        out.extend_from_slice(&tag);
        out
    }

    pub fn seal_body(key: &[u8], dir: u8, n: u32, route: &[u8], plains: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, p) in plains.iter().enumerate() {
            out.extend(seal_record(key, dir, n, i as u32, i + 1 == plains.len(), route, p));
        }
        out
    }

    #[derive(Debug, PartialEq, Eq)]
    pub enum OpenError {
        /// the body ended before a record flagged last (cut at a record's edge or inside one)
        Truncated,
        /// a record's length is under 16 or over RECORD_MAX + 16
        Length,
        /// a record did not authenticate (altered, reordered, from another body or key)
        Tag,
        /// bytes follow the record flagged last
        Trailing,
    }

    impl OpenError {
        pub fn name(&self) -> &'static str {
            match self {
                OpenError::Truncated => "truncated",
                OpenError::Length => "length",
                OpenError::Tag => "tag",
                OpenError::Trailing => "trailing",
            }
        }
    }

    /// Opens a whole body, record by record, as a receiver that keeps none of it whole would: each record is
    /// authenticated before its plaintext is used. A record that fails as not-last is tried as last only when it
    /// ends the body, which is where a last record must be.
    pub fn open_body(key: &[u8], dir: u8, n: u32, route: &[u8], body: &[u8]) -> Result<Vec<Vec<u8>>, OpenError> {
        let cipher = ChaCha20Poly1305::new_from_slice(key).expect("a 32-byte key");
        let aad = aad(route);
        let mut out = Vec::new();
        let mut at = 0usize;
        let mut i = 0u32;
        loop {
            if body.len() - at < 4 {
                return Err(OpenError::Truncated);
            }
            let len = u32::from_be_bytes(body[at..at + 4].try_into().unwrap()) as usize;
            if !(TAG..=RECORD_MAX + TAG).contains(&len) {
                return Err(OpenError::Length);
            }
            if body.len() - at - 4 < len {
                return Err(OpenError::Truncated);
            }
            let rec = &body[at + 4..at + 4 + len];
            let end = at + 4 + len;
            let (ct, tag) = rec.split_at(len - TAG);
            let try_open = |last: bool| -> Option<Vec<u8>> {
                let mut buf = ct.to_vec();
                let tag = chacha20poly1305::Tag::try_from(tag).expect("16 bytes");
                cipher
                    .decrypt_inout_detached(&nonce(dir, last, n, i).into(), &aad, buf.as_mut_slice().into(), &tag)
                    .ok()
                    .map(|_| buf)
            };
            // A receiver knows whether more follows only from the record itself: it tries "not last" first, and
            // "last" second. Exactly one can succeed (the flag is in the nonce).
            if let Some(p) = try_open(false) {
                out.push(p);
                at = end;
                i = i.checked_add(1).ok_or(OpenError::Length)?;
                continue;
            }
            if let Some(p) = try_open(true) {
                out.push(p);
                if end != body.len() {
                    return Err(OpenError::Trailing);
                }
                return Ok(out);
            }
            return Err(OpenError::Tag);
        }
    }

    /// K_find = HKDF(LTK, peer_id, L_FIND_KEY, 32)
    pub fn find_key(link_key: &[u8], peer_id: &[u8]) -> Vec<u8> {
        hkdf(link_key, peer_id, L_FIND_KEY, 32)
    }

    pub fn find_probe(k_find: &[u8], r: &[u8]) -> (Vec<u8>, String) {
        let tag = hmac(k_find, &[L_FIND, r])[..16].to_vec();
        let dgram = format!("GRIMOIRE-LINK-FIND/1 {} {}", super::hex(r), super::hex(&tag));
        (tag, dgram)
    }

    pub fn find_answer(k_find: &[u8], r: &[u8], port: u16) -> (Vec<u8>, String) {
        let tag = hmac(k_find, &[L_HERE, r, &port.to_be_bytes()])[..16].to_vec();
        let dgram = format!("GRIMOIRE-LINK-HERE/1 {} {}", port, super::hex(&tag));
        (tag, dgram)
    }
}

// ---- hex and a small JSON reader ----

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        let _ = write!(s, "{x:02x}");
    }
    s
}

fn unhex(s: &str) -> Vec<u8> {
    assert!(s.len() % 2 == 0 && s.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "lowercase hex: {s}");
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn unhex32(s: &str) -> [u8; 32] {
    unhex(s).try_into().expect("32 bytes")
}

#[derive(Debug, Clone)]
enum J {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn get(&self, k: &str) -> &J {
        match self {
            J::Obj(v) => v.iter().find(|(n, _)| n == k).map(|(_, j)| j).unwrap_or_else(|| panic!("no field {k}")),
            _ => panic!("not an object looking for {k}"),
        }
    }
    fn has(&self, k: &str) -> bool {
        matches!(self, J::Obj(v) if v.iter().any(|(n, _)| n == k))
    }
    fn s(&self) -> &str {
        match self {
            J::Str(s) => s,
            _ => panic!("not a string: {self:?}"),
        }
    }
    fn n(&self) -> i64 {
        match self {
            J::Num(n) => *n,
            _ => panic!("not a number: {self:?}"),
        }
    }
    fn b(&self) -> bool {
        match self {
            J::Bool(b) => *b,
            _ => panic!("not a bool: {self:?}"),
        }
    }
    fn a(&self) -> &[J] {
        match self {
            J::Arr(v) => v,
            _ => panic!("not an array: {self:?}"),
        }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn ws(&mut self) {
        while self.at < self.b.len() && matches!(self.b[self.at], b' ' | b'\n' | b'\r' | b'\t') {
            self.at += 1;
        }
    }
    fn eat(&mut self, c: u8) {
        self.ws();
        assert_eq!(self.b.get(self.at), Some(&c), "expected {} at {}", c as char, self.at);
        self.at += 1;
    }
    fn value(&mut self) -> J {
        self.ws();
        match self.b[self.at] {
            b'{' => {
                self.at += 1;
                let mut v = Vec::new();
                self.ws();
                if self.b[self.at] == b'}' {
                    self.at += 1;
                    return J::Obj(v);
                }
                loop {
                    self.ws();
                    let k = match self.value() {
                        J::Str(s) => s,
                        o => panic!("key {o:?}"),
                    };
                    self.eat(b':');
                    let val = self.value();
                    v.push((k, val));
                    self.ws();
                    match self.b[self.at] {
                        b',' => self.at += 1,
                        b'}' => {
                            self.at += 1;
                            return J::Obj(v);
                        }
                        c => panic!("object: {}", c as char),
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut v = Vec::new();
                self.ws();
                if self.b[self.at] == b']' {
                    self.at += 1;
                    return J::Arr(v);
                }
                loop {
                    v.push(self.value());
                    self.ws();
                    match self.b[self.at] {
                        b',' => self.at += 1,
                        b']' => {
                            self.at += 1;
                            return J::Arr(v);
                        }
                        c => panic!("array: {}", c as char),
                    }
                }
            }
            b'"' => {
                self.at += 1;
                let mut s: Vec<u8> = Vec::new();
                loop {
                    let c = self.b[self.at];
                    self.at += 1;
                    match c {
                        b'"' => return J::Str(String::from_utf8(s).expect("UTF-8")),
                        b'\\' => {
                            let e = self.b[self.at];
                            self.at += 1;
                            let ch = match e {
                                b'"' => '"',
                                b'\\' => '\\',
                                b'/' => '/',
                                b'b' => '\u{8}',
                                b'f' => '\u{c}',
                                b'n' => '\n',
                                b'r' => '\r',
                                b't' => '\t',
                                b'u' => {
                                    let mut u = self.hex4();
                                    if (0xd800..0xdc00).contains(&u) {
                                        assert_eq!(&self.b[self.at..self.at + 2], b"\\u");
                                        self.at += 2;
                                        let lo = self.hex4();
                                        u = 0x10000 + ((u - 0xd800) << 10) + (lo - 0xdc00);
                                    }
                                    char::from_u32(u).expect("a scalar value")
                                }
                                o => panic!("escape {}", o as char),
                            };
                            let mut tmp = [0u8; 4];
                            s.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                        }
                        _ => s.push(c),
                    }
                }
            }
            b't' => {
                self.at += 4;
                J::Bool(true)
            }
            b'f' => {
                self.at += 5;
                J::Bool(false)
            }
            b'n' => {
                self.at += 4;
                J::Null
            }
            _ => {
                let start = self.at;
                while self.at < self.b.len() && (self.b[self.at] == b'-' || self.b[self.at].is_ascii_digit()) {
                    self.at += 1;
                }
                J::Num(std::str::from_utf8(&self.b[start..self.at]).unwrap().parse().expect("an integer"))
            }
        }
    }
    fn hex4(&mut self) -> u32 {
        let v = u32::from_str_radix(std::str::from_utf8(&self.b[self.at..self.at + 4]).unwrap(), 16).unwrap();
        self.at += 4;
        v
    }
}

fn parse(text: &str) -> J {
    let mut r = Reader { b: text.as_bytes(), at: 0 };
    let v = r.value();
    r.ws();
    assert_eq!(r.at, text.len(), "trailing text");
    v
}

// ---- the fixed inputs and the generated file ----

fn seed(what: &str) -> [u8; 32] {
    proto::sha256(&[b"grimoire-link/1 test vector: ", what.as_bytes()])
}

struct Case {
    name: &'static str,
    key: &'static str,
    dir: u8,
    counter: u32,
    route: &'static str,
    plains: Vec<Vec<u8>>,
}

fn cases() -> Vec<Case> {
    vec![
        Case { name: "request, one record", key: "computer_to_kindle", dir: proto::DIR_C2K, counter: 1, route: "/link/v1/library", plains: vec![b"{}".to_vec()] },
        Case {
            name: "response, one record",
            key: "kindle_to_computer",
            dir: proto::DIR_K2C,
            counter: 1,
            route: "/link/v1/library",
            plains: vec![br#"{"ok":false,"error":"not-found"}"#.to_vec()],
        },
        Case {
            name: "response, three records",
            key: "kindle_to_computer",
            dir: proto::DIR_K2C,
            counter: 7,
            route: "/link/v1/page",
            plains: vec![
                br#"{"ok":true,"type":"image/png"}"#.to_vec(),
                b"\x89PNG\r\n\x1a\n first data record: any bytes, of any length up to 65536".to_vec(),
                b"second data record, the last".to_vec(),
            ],
        },
        Case {
            name: "request, three records",
            key: "computer_to_kindle",
            dir: proto::DIR_C2K,
            counter: 9,
            route: "/link/v1/push/body",
            plains: vec![br#"{"transfer":"5d1f0c9a7e6b4f3a8c2d1e0f9a8b7c6d"}"#.to_vec(), b"%PDF-1.7\n".to_vec(), b"%%EOF\n".to_vec()],
        },
    ]
}

fn generate() -> String {
    use proto::*;
    let sk_k = seed("kindle ephemeral secret");
    let sk_c = seed("computer ephemeral secret");
    let n_k = seed("kindle pairing random");
    let n_c = seed("computer pairing random");
    let id_k = seed("kindle device id")[..16].to_vec();
    let id_c = seed("computer device id")[..16].to_vec();
    let name_k = "Kindle Scribe";
    let name_c = "Lucía\u{2019}s MacBook";
    let ps = seed("pairing session")[..16].to_vec();
    let pk_k = x25519_public(&sk_k);
    let pk_c = x25519_public(&sk_c);
    let cm = commit(&pk_c, &n_c);
    let t = pair_transcript(&PairInputs {
        id_k: &id_k,
        name_k: name_k.as_bytes(),
        id_c: &id_c,
        name_c: name_c.as_bytes(),
        pk_k: &pk_k,
        pk_c: &pk_c,
        n_k: &n_k,
        n_c: &n_c,
    });
    let th = sha256(&[&t]);
    let num = number(&th);
    let dh = x25519(&sk_k, &pk_c).unwrap();
    assert_eq!(Some(dh), x25519(&sk_c, &pk_k));
    let pk = pair_keys(&dh, &th);

    let nc = seed("session computer random");
    let ns = seed("session kindle random");
    let ec_s = seed("session computer ephemeral secret");
    let ek_s = seed("session kindle ephemeral secret");
    let (e_c, e_k) = (x25519_public(&ec_s), x25519_public(&ek_s));
    let ts = session_transcript(&pk.peer_id, &nc, &ns, &e_c, &e_k);
    let ths = sha256(&[&ts]);
    let dh_e = x25519(&ek_s, &e_c).unwrap();
    assert_eq!(Some(dh_e), x25519(&ec_s, &e_k));
    let ikm = session_ikm(&pk.link_key, &dh_e);
    let sk = session_keys(&ikm, &ths);

    let r = seed("find random")[..16].to_vec();
    let port = 8765u16;
    let kf = find_key(&pk.link_key, &pk.peer_id);
    let (ptag, pdg) = find_probe(&kf, &r);
    let (atag, adg) = find_answer(&kf, &r, port);

    let mut o = String::new();
    o.push_str("{\n");
    o.push_str("  \"about\": \"Test vectors for docs/LINK-PROTOCOL.md (grimoire-link/1). Every value is lowercase hex unless named otherwise. check-vectors.mjs (Node built-ins only) and rust-check (the Kindle side's crates) recompute every value from the inputs and compare.\",\n");
    o.push_str("  \"protocol\": \"grimoire-link/1\",\n");
    // RFC anchors: the primitives as the standards define them, before any of ours.
    o.push_str("  \"primitives\": {\n");
    o.push_str("    \"x25519_rfc7748_6_1\": {\"alice_secret\": \"77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a\", \"alice_public\": \"8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a\", \"bob_secret\": \"5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb\", \"bob_public\": \"de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f\", \"shared\": \"4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742\"},\n");
    o.push_str("    \"x25519_low_order\": {\"secret\": \"77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a\", \"publics_refused\": [\"0000000000000000000000000000000000000000000000000000000000000000\", \"0100000000000000000000000000000000000000000000000000000000000000\", \"e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800\"]},\n");
    o.push_str("    \"hmac_sha256_rfc4231_2\": {\"key_text\": \"Jefe\", \"data_text\": \"what do ya want for nothing?\", \"mac\": \"5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843\"},\n");
    o.push_str("    \"hkdf_sha256_rfc5869_a1\": {\"ikm\": \"0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b\", \"salt\": \"000102030405060708090a0b0c\", \"info\": \"f0f1f2f3f4f5f6f7f8f9\", \"length\": 42, \"okm\": \"3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865\"},\n");
    o.push_str("    \"chacha20poly1305_rfc8439_2_8_2\": {\"key\": \"808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f\", \"nonce\": \"070000004041424344454647\", \"aad\": \"50515253c0c1c2c3c4c5c6c7\", \"plaintext_text\": \"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.\", \"ciphertext\": \"d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b6116\", \"tag\": \"1ae10b594f09e26a7e902ecbd0600691\"}\n");
    o.push_str("  },\n");

    let _ = write!(
        o,
        "  \"pairing\": {{\n    \"inputs\": {{\n      \"version\": {VERSION},\n      \"kindle_secret\": \"{}\",\n      \"computer_secret\": \"{}\",\n      \"kindle_random\": \"{}\",\n      \"computer_random\": \"{}\",\n      \"kindle_id\": \"{}\",\n      \"computer_id\": \"{}\",\n      \"kindle_name\": \"{}\",\n      \"computer_name\": \"{}\",\n      \"pairing_session\": \"{}\"\n    }},\n",
        hex(&sk_k), hex(&sk_c), hex(&n_k), hex(&n_c), hex(&id_k), hex(&id_c), name_k, name_c, hex(&ps)
    );
    let _ = write!(
        o,
        "    \"derived\": {{\n      \"kindle_public\": \"{}\",\n      \"computer_public\": \"{}\",\n      \"commit\": \"{}\",\n      \"transcript\": \"{}\",\n      \"transcript_hash\": \"{}\",\n      \"number\": \"{:06}\",\n      \"shared\": \"{}\",\n      \"confirm_key\": \"{}\",\n      \"link_key\": \"{}\",\n      \"peer_id\": \"{}\",\n      \"computer_confirm_mac\": \"{}\",\n      \"kindle_confirm_mac\": \"{}\"\n    }},\n",
        hex(&pk_k), hex(&pk_c), hex(&cm), hex(&t), hex(&th), num, hex(&dh), hex(&pk.confirm_key), hex(&pk.link_key), hex(&pk.peer_id), hex(&pk.mac_c), hex(&pk.mac_k)
    );
    let _ = write!(
        o,
        "    \"messages\": {{\n      \"begin_request\": {{\"v\": 1, \"id\": \"{}\", \"name\": \"{}\", \"pub\": \"{}\", \"commit\": \"{}\"}},\n      \"begin_response\": {{\"v\": 1, \"ps\": \"{}\", \"id\": \"{}\", \"name\": \"{}\", \"pub\": \"{}\", \"random\": \"{}\"}},\n      \"reveal_request\": {{\"ps\": \"{}\", \"random\": \"{}\"}},\n      \"reveal_response\": {{\"state\": \"compare\"}},\n      \"confirm_request\": {{\"ps\": \"{}\", \"mac\": \"{}\"}},\n      \"confirm_response_waiting\": {{\"state\": \"waiting\"}},\n      \"status_response_done\": {{\"state\": \"done\", \"mac\": \"{}\"}}\n    }}\n  }},\n",
        hex(&id_c), name_c, hex(&pk_c), hex(&cm), hex(&ps), hex(&id_k), name_k, hex(&pk_k), hex(&n_k), hex(&ps), hex(&n_c), hex(&ps), hex(&pk.mac_c), hex(&pk.mac_k)
    );

    let _ = write!(
        o,
        "  \"session\": {{\n    \"inputs\": {{\n      \"link_key\": \"{}\",\n      \"peer_id\": \"{}\",\n      \"computer_random\": \"{}\",\n      \"kindle_random\": \"{}\",\n      \"computer_ephemeral_secret\": \"{}\",\n      \"kindle_ephemeral_secret\": \"{}\"\n    }},\n    \"derived\": {{\n      \"computer_ephemeral_public\": \"{}\",\n      \"kindle_ephemeral_public\": \"{}\",\n      \"transcript\": \"{}\",\n      \"transcript_hash\": \"{}\",\n      \"ephemeral_shared\": \"{}\",\n      \"session_ikm\": \"{}\",\n      \"session_id\": \"{}\",\n      \"computer_to_kindle\": \"{}\",\n      \"kindle_to_computer\": \"{}\",\n      \"confirm_key\": \"{}\",\n      \"kindle_mac\": \"{}\",\n      \"computer_mac\": \"{}\"\n    }},\n",
        hex(&pk.link_key), hex(&pk.peer_id), hex(&nc), hex(&ns), hex(&ec_s), hex(&ek_s), hex(&e_c), hex(&e_k), hex(&ts), hex(&ths), hex(&dh_e), hex(&ikm), hex(&sk.sid), hex(&sk.c2k), hex(&sk.k2c), hex(&sk.confirm_key), hex(&sk.mac_k), hex(&sk.mac_c)
    );
    let _ = write!(
        o,
        "    \"messages\": {{\n      \"start_request\": {{\"v\": 1, \"peer\": \"{}\", \"random\": \"{}\", \"pub\": \"{}\"}},\n      \"start_response\": {{\"v\": 1, \"sid\": \"{}\", \"random\": \"{}\", \"pub\": \"{}\", \"mac\": \"{}\"}},\n      \"confirm_request\": {{\"sid\": \"{}\", \"mac\": \"{}\"}},\n      \"confirm_response\": {{\"ok\": true}}\n    }}\n  }},\n",
        hex(&pk.peer_id), hex(&nc), hex(&e_c), hex(&sk.sid), hex(&ns), hex(&e_k), hex(&sk.mac_k), hex(&sk.sid), hex(&sk.mac_c)
    );

    o.push_str("  \"bodies\": [\n");
    let cs = cases();
    for (ci, c) in cs.iter().enumerate() {
        let key = if c.dir == DIR_C2K { &sk.c2k } else { &sk.k2c };
        let plains: Vec<&[u8]> = c.plains.iter().map(|p| p.as_slice()).collect();
        let body = seal_body(key, c.dir, c.counter, c.route.as_bytes(), &plains);
        let _ = write!(
            o,
            "    {{\n      \"name\": \"{}\",\n      \"key\": \"{}\",\n      \"direction\": {},\n      \"counter\": {},\n      \"route\": \"{}\",\n      \"aad\": \"{}\",\n      \"records\": [\n",
            c.name, c.key, c.dir, c.counter, c.route, hex(&aad(c.route.as_bytes()))
        );
        for (i, p) in c.plains.iter().enumerate() {
            let last = i + 1 == c.plains.len();
            let rec = seal_record(key, c.dir, c.counter, i as u32, last, c.route.as_bytes(), p);
            let _ = write!(
                o,
                "        {{\"index\": {i}, \"last\": {last}, \"plaintext\": \"{}\", \"nonce\": \"{}\", \"record\": \"{}\"}}{}\n",
                hex(p), hex(&nonce(c.dir, last, c.counter, i as u32)), hex(&rec), if last { "" } else { "," }
            );
        }
        let _ = write!(o, "      ],\n      \"body\": \"{}\",\n      \"expect\": \"ok\"\n    }},\n", hex(&body));
        let _ = ci;
    }
    // The failures, all made from the three-record response.
    let c = &cs[2];
    let plains: Vec<&[u8]> = c.plains.iter().map(|p| p.as_slice()).collect();
    let body = seal_body(&sk.k2c, c.dir, c.counter, c.route.as_bytes(), &plains);
    let r0 = seal_record(&sk.k2c, c.dir, c.counter, 0, false, c.route.as_bytes(), plains[0]);
    let r1 = seal_record(&sk.k2c, c.dir, c.counter, 1, false, c.route.as_bytes(), plains[1]);
    let r2 = seal_record(&sk.k2c, c.dir, c.counter, 2, true, c.route.as_bytes(), plains[2]);
    let cut_at_edge = [r0.clone(), r1.clone()].concat();
    let cut_inside = body[..body.len() - 5].to_vec();
    let mut flipped = body.clone();
    flipped[r0.len() + 4 + 3] ^= 0x01;
    let swapped = [r0.clone(), r2.clone(), r1.clone()].concat();
    let mut trailing = body.clone();
    trailing.push(0);
    let other_route = c.route; // the same body opened under another route fails
    let failures: Vec<(&str, Vec<u8>, &str, &str)> = vec![
        ("truncated at a record's edge (the last record dropped)", cut_at_edge, "truncated", other_route),
        ("truncated inside the last record", cut_inside, "truncated", other_route),
        ("one bit flipped in the first data record", flipped, "tag", other_route),
        ("the two data records swapped", swapped, "tag", other_route),
        ("a byte after the last record", trailing, "trailing", other_route),
        ("opened under another route", body.clone(), "tag", "/link/v1/cover"),
    ];
    for (fi, (name, b, expect, route)) in failures.iter().enumerate() {
        let got = open_body(&sk.k2c, c.dir, c.counter, route.as_bytes(), b).err().map(|e| e.name()).unwrap_or("ok");
        assert_eq!(got, *expect, "{name}");
        let _ = write!(
            o,
            "    {{\n      \"name\": \"{}\",\n      \"key\": \"kindle_to_computer\",\n      \"direction\": {},\n      \"counter\": {},\n      \"route\": \"{}\",\n      \"body\": \"{}\",\n      \"expect\": \"{}\"\n    }}{}\n",
            name, c.dir, c.counter, route, hex(b), expect, if fi + 1 == failures.len() { "" } else { "," }
        );
    }
    o.push_str("  ],\n");

    let _ = write!(
        o,
        "  \"find\": {{\n    \"inputs\": {{\"link_key\": \"{}\", \"peer_id\": \"{}\", \"random\": \"{}\", \"port\": {port}}},\n    \"derived\": {{\"find_key\": \"{}\", \"probe_tag\": \"{}\", \"probe\": \"{}\", \"answer_tag\": \"{}\", \"answer\": \"{}\"}}\n  }}\n",
        hex(&pk.link_key), hex(&pk.peer_id), hex(&r), hex(&kf), hex(&ptag), pdg, hex(&atag), adg
    );
    o.push_str("}\n");
    o
}

// ---- the check ----

struct Check {
    failed: usize,
    passed: usize,
}

impl Check {
    fn eq(&mut self, what: &str, got: &[u8], want_hex: &str) {
        if hex(got) == want_hex {
            self.passed += 1;
        } else {
            self.failed += 1;
            eprintln!("MISMATCH {what}\n  got  {}\n  want {want_hex}", hex(got));
        }
    }
    fn eq_text(&mut self, what: &str, got: &str, want: &str) {
        if got == want {
            self.passed += 1;
        } else {
            self.failed += 1;
            eprintln!("MISMATCH {what}\n  got  {got}\n  want {want}");
        }
    }
    fn ok(&mut self, what: &str, cond: bool) {
        if cond {
            self.passed += 1;
        } else {
            self.failed += 1;
            eprintln!("FAILED {what}");
        }
    }
}

fn check(text: &str) -> Check {
    use proto::*;
    let v = parse(text);
    let mut k = Check { failed: 0, passed: 0 };

    let p = v.get("primitives");
    let x = p.get("x25519_rfc7748_6_1");
    let (a, b) = (unhex32(x.get("alice_secret").s()), unhex32(x.get("bob_secret").s()));
    k.eq("rfc7748 alice public", &x25519_public(&a), x.get("alice_public").s());
    k.eq("rfc7748 bob public", &x25519_public(&b), x.get("bob_public").s());
    k.eq("rfc7748 shared", &x25519(&a, &unhex32(x.get("bob_public").s())).unwrap(), x.get("shared").s());
    let lo = p.get("x25519_low_order");
    for pk in lo.get("publics_refused").a() {
        k.ok(&format!("low-order public {} refused", pk.s()), x25519(&unhex32(lo.get("secret").s()), &unhex32(pk.s())).is_none());
    }
    let h = p.get("hmac_sha256_rfc4231_2");
    k.eq("rfc4231 hmac", &hmac(h.get("key_text").s().as_bytes(), &[h.get("data_text").s().as_bytes()]), h.get("mac").s());
    let hk = p.get("hkdf_sha256_rfc5869_a1");
    k.eq(
        "rfc5869 hkdf",
        &hkdf(&unhex(hk.get("ikm").s()), &unhex(hk.get("salt").s()), &unhex(hk.get("info").s()), hk.get("length").n() as usize),
        hk.get("okm").s(),
    );
    let c = p.get("chacha20poly1305_rfc8439_2_8_2");
    {
        use chacha20poly1305::aead::AeadInOut;
        use chacha20poly1305::{ChaCha20Poly1305, KeyInit};
        let cipher = ChaCha20Poly1305::new_from_slice(&unhex(c.get("key").s())).unwrap();
        let mut buf = c.get("plaintext_text").s().as_bytes().to_vec();
        let nonce: [u8; 12] = unhex(c.get("nonce").s()).try_into().unwrap();
        let tag = cipher.encrypt_inout_detached(&nonce.into(), &unhex(c.get("aad").s()), buf.as_mut_slice().into()).unwrap();
        k.eq("rfc8439 ciphertext", &buf, c.get("ciphertext").s());
        k.eq("rfc8439 tag", &tag, c.get("tag").s());
    }

    let pr = v.get("pairing");
    let i = pr.get("inputs");
    let d = pr.get("derived");
    k.ok("pairing version", i.get("version").n() == VERSION as i64);
    let sk_k = unhex32(i.get("kindle_secret").s());
    let sk_c = unhex32(i.get("computer_secret").s());
    let n_k = unhex32(i.get("kindle_random").s());
    let n_c = unhex32(i.get("computer_random").s());
    let id_k = unhex(i.get("kindle_id").s());
    let id_c = unhex(i.get("computer_id").s());
    let name_k = i.get("kindle_name").s().as_bytes().to_vec();
    let name_c = i.get("computer_name").s().as_bytes().to_vec();
    let pk_k = x25519_public(&sk_k);
    let pk_c = x25519_public(&sk_c);
    k.eq("kindle public", &pk_k, d.get("kindle_public").s());
    k.eq("computer public", &pk_c, d.get("computer_public").s());
    let cm = commit(&pk_c, &n_c);
    k.eq("commit", &cm, d.get("commit").s());
    let t = pair_transcript(&PairInputs { id_k: &id_k, name_k: &name_k, id_c: &id_c, name_c: &name_c, pk_k: &pk_k, pk_c: &pk_c, n_k: &n_k, n_c: &n_c });
    k.eq("pair transcript", &t, d.get("transcript").s());
    let th = sha256(&[&t]);
    k.eq("pair transcript hash", &th, d.get("transcript_hash").s());
    k.eq_text("number", &format!("{:06}", number(&th)), d.get("number").s());
    let dh_k = x25519(&sk_k, &pk_c).unwrap();
    let dh_c = x25519(&sk_c, &pk_k).unwrap();
    k.ok("both sides' shared secrets agree", same(&dh_k, &dh_c));
    k.eq("shared", &dh_k, d.get("shared").s());
    let keys = pair_keys(&dh_k, &th);
    k.eq("pair confirm key", &keys.confirm_key, d.get("confirm_key").s());
    k.eq("link key", &keys.link_key, d.get("link_key").s());
    k.eq("peer id", &keys.peer_id, d.get("peer_id").s());
    k.eq("computer confirm mac", &keys.mac_c, d.get("computer_confirm_mac").s());
    k.eq("kindle confirm mac", &keys.mac_k, d.get("kindle_confirm_mac").s());
    let m = pr.get("messages");
    let ps = i.get("pairing_session").s();
    k.eq_text("begin_request id", m.get("begin_request").get("id").s(), &hex(&id_c));
    k.eq_text("begin_request name", m.get("begin_request").get("name").s(), i.get("computer_name").s());
    k.eq_text("begin_request pub", m.get("begin_request").get("pub").s(), &hex(&pk_c));
    k.eq_text("begin_request commit", m.get("begin_request").get("commit").s(), &hex(&cm));
    k.eq_text("begin_response ps", m.get("begin_response").get("ps").s(), ps);
    k.eq_text("begin_response pub", m.get("begin_response").get("pub").s(), &hex(&pk_k));
    k.eq_text("begin_response random", m.get("begin_response").get("random").s(), &hex(&n_k));
    k.eq_text("reveal_request random", m.get("reveal_request").get("random").s(), &hex(&n_c));
    k.eq_text("confirm_request mac", m.get("confirm_request").get("mac").s(), &hex(&keys.mac_c));
    k.eq_text("status_response_done mac", m.get("status_response_done").get("mac").s(), &hex(&keys.mac_k));
    k.ok("a wrong reveal fails the commit", !same(&commit(&pk_c, &n_k), &cm));

    let se = v.get("session");
    let si = se.get("inputs");
    let sd = se.get("derived");
    let ltk = unhex(si.get("link_key").s());
    let peer = unhex(si.get("peer_id").s());
    k.eq("session link key is the pairing's", &ltk, &hex(&keys.link_key));
    k.eq("session peer id is the pairing's", &peer, &hex(&keys.peer_id));
    let ec_s = unhex32(si.get("computer_ephemeral_secret").s());
    let ek_s = unhex32(si.get("kindle_ephemeral_secret").s());
    let (e_c, e_k) = (x25519_public(&ec_s), x25519_public(&ek_s));
    k.eq("computer ephemeral public", &e_c, sd.get("computer_ephemeral_public").s());
    k.eq("kindle ephemeral public", &e_k, sd.get("kindle_ephemeral_public").s());
    let ts = session_transcript(&peer, &unhex(si.get("computer_random").s()), &unhex(si.get("kindle_random").s()), &e_c, &e_k);
    k.eq("session transcript", &ts, sd.get("transcript").s());
    let ths = sha256(&[&ts]);
    k.eq("session transcript hash", &ths, sd.get("transcript_hash").s());
    let dh_e = x25519(&ek_s, &e_c).unwrap();
    k.ok("both sides' ephemeral secrets agree", same(&dh_e, &x25519(&ec_s, &e_k).unwrap()));
    k.eq("ephemeral shared", &dh_e, sd.get("ephemeral_shared").s());
    let ikm = session_ikm(&ltk, &dh_e);
    k.eq("session ikm", &ikm, sd.get("session_ikm").s());
    let s = session_keys(&ikm, &ths);
    k.eq("session id", &s.sid, sd.get("session_id").s());
    k.eq("computer to kindle key", &s.c2k, sd.get("computer_to_kindle").s());
    k.eq("kindle to computer key", &s.k2c, sd.get("kindle_to_computer").s());
    k.eq("session confirm key", &s.confirm_key, sd.get("confirm_key").s());
    k.eq("kindle session mac", &s.mac_k, sd.get("kindle_mac").s());
    k.eq("computer session mac", &s.mac_c, sd.get("computer_mac").s());
    let sm = se.get("messages");
    k.eq_text("start_request pub", sm.get("start_request").get("pub").s(), &hex(&e_c));
    k.eq_text("start_response pub", sm.get("start_response").get("pub").s(), &hex(&e_k));
    k.eq_text("start_response sid", sm.get("start_response").get("sid").s(), &hex(&s.sid));
    k.eq_text("start_response mac", sm.get("start_response").get("mac").s(), &hex(&s.mac_k));
    k.eq_text("confirm_request mac", sm.get("confirm_request").get("mac").s(), &hex(&s.mac_c));

    for b in v.get("bodies").a() {
        let name = b.get("name").s();
        let key = if b.get("key").s() == "computer_to_kindle" { &s.c2k } else { &s.k2c };
        let dir = b.get("direction").n() as u8;
        let n = b.get("counter").n() as u32;
        let route = b.get("route").s().as_bytes();
        let body = unhex(b.get("body").s());
        let expect = b.get("expect").s();
        let got = open_body(key, dir, n, route, &body);
        match (&got, expect) {
            (Ok(plains), "ok") => {
                k.ok(&format!("{name}: opens"), true);
                k.eq(&format!("{name}: aad"), &aad(route), b.get("aad").s());
                let recs = b.get("records").a();
                k.ok(&format!("{name}: record count"), recs.len() == plains.len());
                let mut resealed = Vec::new();
                for (ri, r) in recs.iter().enumerate() {
                    let last = r.get("last").b();
                    k.ok(&format!("{name}: record {ri} last flag"), last == (ri + 1 == recs.len()));
                    k.eq(&format!("{name}: record {ri} plaintext"), &plains[ri], r.get("plaintext").s());
                    k.eq(&format!("{name}: record {ri} nonce"), &nonce(dir, last, n, ri as u32), r.get("nonce").s());
                    let rec = seal_record(key, dir, n, ri as u32, last, route, &unhex(r.get("plaintext").s()));
                    k.eq(&format!("{name}: record {ri} sealed"), &rec, r.get("record").s());
                    resealed.extend(rec);
                }
                k.eq(&format!("{name}: body"), &resealed, b.get("body").s());
            }
            (Err(e), want) => k.eq_text(&format!("{name}: refused as"), e.name(), want),
            (Ok(_), want) => k.eq_text(&format!("{name}: refused as"), "ok", want),
        }
    }

    let f = v.get("find");
    let fi = f.get("inputs");
    let fd = f.get("derived");
    let kf = find_key(&unhex(fi.get("link_key").s()), &unhex(fi.get("peer_id").s()));
    k.eq("find key", &kf, fd.get("find_key").s());
    let r = unhex(fi.get("random").s());
    let (ptag, pdg) = find_probe(&kf, &r);
    k.eq("probe tag", &ptag, fd.get("probe_tag").s());
    k.eq_text("probe", &pdg, fd.get("probe").s());
    let (atag, adg) = find_answer(&kf, &r, fi.get("port").n() as u16);
    k.eq("answer tag", &atag, fd.get("answer_tag").s());
    k.eq_text("answer", &adg, fd.get("answer").s());
    k.ok("vectors have every section", v.has("primitives") && v.has("pairing") && v.has("session") && v.has("bodies") && v.has("find"));
    k
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("generate") => {
            let text = generate();
            let k = check(&text);
            if k.failed != 0 {
                eprintln!("the generated file does not check: {} failures", k.failed);
                return ExitCode::FAILURE;
            }
            print!("{text}");
            ExitCode::SUCCESS
        }
        Some("check") => {
            let path = args.get(2).map(String::as_str).unwrap_or("../vectors.json");
            let text = std::fs::read_to_string(path).expect("the vectors file");
            let k = check(&text);
            println!("rust-check: {} values agree, {} differ ({path})", k.passed, k.failed);
            if k.failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        _ => {
            eprintln!("usage: link-vectors-check generate | check [vectors.json]");
            ExitCode::from(2)
        }
    }
}
