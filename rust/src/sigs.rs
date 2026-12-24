//! The maintainers' signatures (issue #426; DESIGN.md "Package and update provenance").
//!
//! What is signed: the Package Store's catalog (`index.json`, with its revocation list inside it) and each
//! release's KPM manifest, which the update feed publishes as `release.json`. A signature is a detached file
//! beside the file it signs, its name the signed file's with `.sig` added, holding the 64 bytes of an Ed25519
//! signature (RFC 8032) over the signed file's exact bytes and nothing else: what `openssl pkeyutl -sign -rawin`
//! writes (tools/sign-release.sh). A signature is good when any one of the maintainers' keys built in verifies
//! it (maintainer_keys.txt, one line a key): every listed maintainer can sign alone, and adding one is a line.
//!
//! The keys are only ever public halves. The private ones stay offline with each maintainer; CI never holds one
//! (docs/RELEASING.md, "Signing").

/// The bytes of a signature file: an Ed25519 signature, nothing before or after it.
pub const SIG_LEN: usize = 64;
/// The bytes of an Ed25519 public key.
pub const KEY_LEN: usize = 32;
/// A signature file is read up to this many bytes (one more than a signature, so a longer file is refused).
pub const SIG_FILE_MAX: usize = SIG_LEN + 1;

/// One maintainer's key: its 32 bytes, and whose it is (the rest of its line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaintainerKey {
    pub key: [u8; KEY_LEN],
    pub name: &'static str,
}

/// Why a signature was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SigError {
    /// the file is not 64 bytes, or holds no signature at all
    Malformed,
    /// no listed key verifies it (another key's, or the signed bytes changed)
    NotListed,
}

const KEYS_TEXT: &str = include_str!("maintainer_keys.txt");

/// The seed of the test key: the SHA-256 of this sentence, so anyone can derive it and nothing real is signed with
/// it. tests/sign_fixture.py signs the simulator's fixtures with it; the unit tests below sign with it too.
#[cfg(any(test, feature = "sim"))]
pub const TEST_SEED_TEXT: &str = "grimoire-scribe test signing key: public on purpose, signs only test fixtures";

/// The test key's public half (of TEST_SEED_TEXT's seed): only the simulator's and the unit tests' builds take it,
/// never the Kindle's, so the scenarios can sign their catalogs and feeds.
#[cfg(any(test, feature = "sim"))]
pub const TEST_KEY: MaintainerKey = MaintainerKey {
    key: [
        0x78, 0x95, 0x8c, 0xfe, 0x0a, 0x2d, 0x6a, 0xba, 0x0f, 0xd2, 0x99, 0x74, 0x3a, 0x20, 0x62, 0x9b, 0x2e, 0x51, 0x61, 0xfb, 0x80, 0xc7,
        0x50, 0x1c, 0xef, 0x7d, 0xd6, 0xb0, 0xcb, 0xbf, 0x8d, 0x3d,
    ],
    name: "test key (simulator and tests only)",
};

/// A signature by the test key, for the unit tests of the modules that verify (the catalog, the update feed).
#[cfg(test)]
pub fn test_sign(data: &[u8]) -> Vec<u8> {
    let kp = ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new(crate::sha256::sha256(TEST_SEED_TEXT.as_bytes())));
    kp.sk.sign(data, None).as_ref().to_vec()
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 32 bytes from 64 hex digits, or None.
pub fn key_from_hex(hex: &str) -> Option<[u8; KEY_LEN]> {
    let b = hex.as_bytes();
    if b.len() != KEY_LEN * 2 {
        return None;
    }
    let mut out = [0u8; KEY_LEN];
    for (i, o) in out.iter_mut().enumerate() {
        *o = (hex_digit(b[2 * i])? << 4) | hex_digit(b[2 * i + 1])?;
    }
    Some(out)
}

/// The keys of a list in maintainer_keys.txt's form: a line is a key's 64 hex digits, a space and whose it is;
/// blank lines and lines starting with `#` are skipped. A line that is neither is an error, as is a list with
/// no key or one key twice (the unit test holds the built-in list to it).
pub fn keys_parse(text: &'static str) -> Result<Vec<MaintainerKey>, String> {
    let mut out: Vec<MaintainerKey> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (hex, name) = line.split_once(' ').unwrap_or((line, ""));
        let Some(key) = key_from_hex(hex) else {
            return Err(format!("line {}: not 64 hex digits", n + 1));
        };
        if ed25519_compact::PublicKey::from_slice(&key).is_err() {
            return Err(format!("line {}: not an Ed25519 public key", n + 1));
        }
        if out.iter().any(|k| k.key == key) {
            return Err(format!("line {}: the key is listed twice", n + 1));
        }
        out.push(MaintainerKey { key, name: name.trim() });
    }
    if out.is_empty() {
        return Err("no key".into());
    }
    Ok(out)
}

/// The keys whose signatures this build takes: maintainer_keys.txt's (and, in the simulator's and the unit
/// tests' builds, TEST_KEY's).
pub fn maintainer_keys() -> Vec<MaintainerKey> {
    #[allow(unused_mut)]
    let mut keys = keys_parse(KEYS_TEXT).unwrap_or_default();
    #[cfg(any(test, feature = "sim"))]
    keys.push(TEST_KEY);
    keys
}

/// Whether `sig` (a signature file's bytes) is an Ed25519 signature over `data` by one of `keys`: the name of the
/// first key that verifies it, or why not.
pub fn verify_with(keys: &[MaintainerKey], data: &[u8], sig: &[u8]) -> Result<&'static str, SigError> {
    if sig.len() != SIG_LEN {
        return Err(SigError::Malformed);
    }
    let Ok(signature) = ed25519_compact::Signature::from_slice(sig) else { return Err(SigError::Malformed) };
    for k in keys {
        let Ok(pk) = ed25519_compact::PublicKey::from_slice(&k.key) else { continue };
        if pk.verify(data, &signature).is_ok() {
            return Ok(k.name);
        }
    }
    Err(SigError::NotListed)
}

/// verify_with the keys this build takes (maintainer_keys).
pub fn verify(data: &[u8], sig: &[u8]) -> Result<&'static str, SigError> {
    verify_with(&maintainer_keys(), data, sig)
}

/// A key's fingerprint: the SHA-256 of its 32 bytes, in hex (what docs/RELEASING.md prints for each key).
pub fn key_fingerprint(key: &[u8; KEY_LEN]) -> String {
    crate::sha256::sha256_of(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    // A key pair made in the test from a seed (no key of a real maintainer is ever here).
    fn pair(seed: u8) -> ed25519_compact::KeyPair {
        ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([seed; 32]))
    }

    fn listed(kp: &ed25519_compact::KeyPair, name: &'static str) -> MaintainerKey {
        MaintainerKey { key: *kp.pk, name }
    }

    // The built-in list reads whole: at least one key, each a real Ed25519 key, none twice; and the owner's key
    // is the one whose fingerprint docs/RELEASING.md gives.
    #[test]
    fn the_built_in_keys_read() {
        let keys = keys_parse(KEYS_TEXT).unwrap();
        assert!(!keys.is_empty());
        assert_eq!(key_fingerprint(&keys[0].key), "be4f72a5db42fc298da5cb16bf9566ee66fb5a969b89c9f1678e21468282fb75");
        assert!(keys[0].name.starts_with("ganten1998"));
        // (and the test key is the simulator's and the tests' only)
        assert!(maintainer_keys().contains(&TEST_KEY));
        assert!(!keys.contains(&TEST_KEY));
        // (the test key is its seed's: what tests/sign_fixture.py signs with is what the simulator takes)
        assert_eq!(verify(b"fixture", &test_sign(b"fixture")), Ok(TEST_KEY.name));
        assert_eq!(verify_with(&keys, b"fixture", &test_sign(b"fixture")), Err(SigError::NotListed));
    }

    #[test]
    fn a_bad_list_is_refused() {
        assert!(keys_parse("# nothing\n\n").is_err());
        assert!(keys_parse("abcd someone\n").is_err());
        let k = "9ef20b4d6998b8fa67d108ea09ece3c3ba97e05a3239090ebdbaa5b601fbfc55";
        assert!(keys_parse(Box::leak(format!("{k} a\n{k} b\n").into_boxed_str())).is_err());
        assert_eq!(keys_parse(Box::leak(format!("# c\n{k} a b c\n").into_boxed_str())).unwrap()[0].name, "a b c");
    }

    // RFC 8032's test vectors 1 and 2 verify with their keys and fail with the other's: the crate is the
    // Ed25519 of the RFC.
    #[test]
    fn rfc_8032_vectors_verify() {
        let k1 = key_from_hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a").unwrap();
        let s1 = hex("e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b");
        let k2 = key_from_hex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c").unwrap();
        let s2 = hex("92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00");
        let one = [MaintainerKey { key: k1, name: "one" }];
        let two = [MaintainerKey { key: k2, name: "two" }];
        assert_eq!(verify_with(&one, b"", &s1), Ok("one"));
        assert_eq!(verify_with(&two, &[0x72], &s2), Ok("two"));
        assert_eq!(verify_with(&two, b"", &s1), Err(SigError::NotListed));
        assert_eq!(verify_with(&one, &[0x72], &s2), Err(SigError::NotListed));
    }

    // Good, bad, wrong key, missing, and a second listed key: a signature by any listed key is taken; one over
    // other bytes, by an unlisted key, cut, lengthened or absent is not.
    #[test]
    fn a_signature_is_taken_from_any_listed_key_and_nothing_else() {
        let owner = pair(1);
        let second = pair(2);
        let stranger = pair(3);
        let keys = [listed(&owner, "owner"), listed(&second, "second")];
        let data = b"{\"version\": 1}\n";
        let by_owner = owner.sk.sign(data, None);
        let by_second = second.sk.sign(data, None);
        let by_stranger = stranger.sk.sign(data, None);
        assert_eq!(verify_with(&keys, data, by_owner.as_ref()), Ok("owner"));
        assert_eq!(verify_with(&keys, data, by_second.as_ref()), Ok("second"), "a second listed key");
        assert_eq!(verify_with(&keys[..1], data, by_second.as_ref()), Err(SigError::NotListed), "a key not (yet) listed");
        assert_eq!(verify_with(&keys, data, by_stranger.as_ref()), Err(SigError::NotListed), "the wrong key");
        assert_eq!(verify_with(&keys, b"{\"version\": 2}\n", by_owner.as_ref()), Err(SigError::NotListed), "other bytes");
        let mut flipped = by_owner.as_ref().to_vec();
        flipped[10] ^= 1;
        assert_eq!(verify_with(&keys, data, &flipped), Err(SigError::NotListed), "a changed signature");
        assert_eq!(verify_with(&keys, data, &[]), Err(SigError::Malformed), "missing");
        assert_eq!(verify_with(&keys, data, &by_owner.as_ref()[..63]), Err(SigError::Malformed), "cut");
        let mut longer = by_owner.as_ref().to_vec();
        longer.push(b'\n');
        assert_eq!(verify_with(&keys, data, &longer), Err(SigError::Malformed), "a newline after it");
        assert_eq!(verify_with(&[], data, by_owner.as_ref()), Err(SigError::NotListed), "no key at all");
    }
}
