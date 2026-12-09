# Link protocol (grimoire-link/1)

How Grimoire on a Kindle or a Supernote and a paired computer (Napture) find each other, pair once, and then
talk over an encrypted session on the local network. This document is the contract for both sides: the
Kindle side in this repository (`rust/src/link.rs`, `rust/src/linkhttp.rs`, `rust/src/linkfind.rs`) and the
computer side in Napture. `docs/link-protocol/vectors.json` holds test vectors for every derived value;
`docs/link-protocol/check-vectors.mjs` (Node built-ins only) and `docs/link-protocol/rust-check/` (the
crates the Kindle side uses) both reproduce them.

Status: draft for review. Nothing here is implemented yet.

Contents:

1. Overview
2. Notation and primitives
3. Identities and names
4. Discovery
5. Pairing
6. Keys and peers
7. Sessions
8. Sealed messages
9. Operations
10. Errors
11. Limits
12. Primitives and crates
13. Test vectors
14. Rust API contract
15. Checklist for Napture

"The Kindle" means the device that runs Grimoire (a Kindle, or a Supernote where the same core runs). "The
computer" means the paired desktop app. "Must" marks a rule a conforming side follows without exception.

## 1. Overview

The link lets one computer at a time per pairing read the Kindle's Library (the listing, covers, page images,
folder icons), hear when it changes, watch Live view, and offer a PDF that the Kindle imports only after its
user says yes. Nothing else crosses the link: no notebook is written from the computer, there is no input
into the Kindle, and there is no screenshot route.

The design in brief:

- **Pairing is numeric comparison with a commitment.** The user opens a pairing card on the Kindle. Both
  sides use fresh X25519 keys and fresh randoms. The computer commits to its random and key before it sees
  the Kindle's; the Kindle reveals its own only once it holds that commitment. Both screens then show a
  6-digit number computed from the whole transcript, and the user confirms on both that the numbers match.
  A machine in the middle wins with probability at most 1 in 10^6 per attempt, and each attempt needs the
  user to open the card.
- **One long-term key per paired computer**, derived from the pairing, kept on the Kindle in Grimoire's
  private state folder (never in the storage USB exposes) and on the computer under the operating system's
  key store.
- **Sessions without clocks.** A session starts with a challenge and response: fresh randoms and fresh
  X25519 keys from both ends, authenticated by the long-term key. Session keys come from both the long-term
  key and the fresh exchange, so a long-term key read later does not open sessions recorded before.
- **Everything after pairing is sealed** with ChaCha20-Poly1305: every request and response body, in records
  of at most 64 KiB, each with a nonce made from a direction byte, a per-session request counter and a
  record index, and a flag on the last record so that a cut body is detected. The Kindle keeps the highest
  counter seen (with a small window for requests that arrive out of order) and refuses a repeat.
- **The pairing card is the only way in.** With the card closed, no request changes anything on the
  Kindle's screen, and the Kindle announces itself to the network only while the card is open.

Transport: HTTP/1.0 to the port the Kindle's share server uses (Settings, the same port as Share), on the
local network. Discovery uses UDP port 47823. The link works only while its Settings row is on and the
Kindle is awake.

## 2. Notation and primitives

### 2.1 Encodings

| Notation | Meaning |
| --- | --- |
| `a \|\| b` | concatenation of byte strings |
| `u8(x)`, `u16be(x)`, `u32be(x)` | x as 1, 2 or 4 bytes, big-endian |
| `lp(x)` | `u16be(len(x)) \|\| x`: a length-prefixed field (len(x) at most 65535) |
| `x[a..b]` | bytes a (inclusive) to b (exclusive) of x |
| hex | lowercase hexadecimal, two digits a byte, no prefix |
| `"text"` | the ASCII bytes of the text, no terminator |

Messages that are not sealed are JSON objects (UTF-8). Binary values in JSON are lowercase hex strings of
the exact length given; a receiver refuses any other length or any other character. (Node's
`Buffer.from(s, 'hex')` does not refuse bad input by itself: check `^[0-9a-f]{N}$` first.) A receiver
refuses a JSON body with a member it needs missing, of the wrong type, or given twice.

### 2.2 Primitives

| Name | Definition |
| --- | --- |
| `H(x)` | SHA-256 (FIPS 180-4) |
| `HMAC(k, x)` | HMAC-SHA256 (RFC 2104) |
| `HKDF(ikm, salt, info, L)` | HKDF-SHA256 (RFC 5869): Extract with salt, then Expand with info to L bytes. Node's `crypto.hkdfSync('sha256', ikm, salt, info, L)` is exactly this. |
| `X25519(k, u)` | RFC 7748. The all-zero result (a low-order public key) is refused: the step that computed it fails. |
| `pub(k)` | `X25519(k, 9)`: the public key of secret k |
| `AEAD(key, nonce, aad, p)` | ChaCha20-Poly1305 (RFC 8439): 32-byte key, 12-byte nonce, 16-byte tag appended to the ciphertext |

Every comparison of a MAC, a commitment or a tag takes the same time wherever the inputs differ
(`subtle::ConstantTimeEq` on the Kindle, `crypto.timingSafeEqual` on the computer, after an equal-length
check on public lengths). Randomness comes from the operating system: `/dev/urandom` on the Kindle
(`util::random_fill`), `crypto.randomBytes` on the computer. A side that cannot get randomness refuses the
step.

### 2.3 Labels

Every label is ASCII, starts with `grimoire-link/1 `, and appears in exactly one place:

| Label | Used for |
| --- | --- |
| `grimoire-link/1 commit` | the computer's commitment |
| `grimoire-link/1 pair` | the pairing transcript |
| `grimoire-link/1 number` | the 6-digit number |
| `grimoire-link/1 pair confirm key` | the key of the pairing's confirm MACs |
| `grimoire-link/1 link key` | the long-term key |
| `grimoire-link/1 peer id` | the peer id |
| `grimoire-link/1 computer confirms`, `grimoire-link/1 kindle confirms` | the pairing's confirm MACs |
| `grimoire-link/1 session` | the session transcript |
| `grimoire-link/1 session id` | the session id |
| `grimoire-link/1 computer to kindle`, `grimoire-link/1 kindle to computer` | the two session keys |
| `grimoire-link/1 session confirm key` | the key of the session's MACs |
| `grimoire-link/1 kindle session`, `grimoire-link/1 computer session` | the session's MACs |
| `grimoire-link/1 record` | the associated data of every sealed record |
| `grimoire-link/1 find key`, `grimoire-link/1 find`, `grimoire-link/1 here` | finding a paired Kindle |

A later protocol version changes the prefix (`grimoire-link/2 `) and the routes (`/link/v2/`). There is no
negotiation: the version is in every transcript, and a side speaks one version.

## 3. Identities and names

**Device ids.** Each side makes a 16-byte random device id once and keeps it (the Kindle in its peer file,
section 6.1; the computer in its settings). Device ids are not secret. They go into the pairing transcript,
so the number covers them.

**Names.** Each side sends a display name: the Kindle its link name (the model's name, "Kindle Scribe", unless its user
renamed it), the
computer a name its user recognises (the computer's name, say). A name on the wire must be:

- valid UTF-8, 1 to 64 Unicode scalar values and at most 128 bytes;
- free of control characters (U+0000 to U+001F, U+007F to U+009F), line and paragraph separators (U+2028,
  U+2029), bidirectional formatting characters (U+061C, U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069)
  and U+FEFF;
- without white space at either end.

The sender cleans its own name to these rules before it sends it. **A receiver refuses a name that breaks
them; it never repairs one**, so that both sides hash exactly the same bytes. A name is shown as text,
never interpreted as markup. Names are not authenticated until the user compares the number (section 5.6).

## 4. Discovery

Discovery only tells a computer where to send requests. Nothing it says is trusted: pairing and sessions
authenticate everything that matters.

### 4.1 While the pairing card is open

The Kindle broadcasts, every 2 s, to `255.255.255.255:47823`:

```
GRIMOIRE-LINK-CARD/1 {"v":1,"name":"<the Kindle's name>","port":<the HTTP port>}
```

and answers the datagram `GRIMOIRE-LINK-PROBE/1` (from any address, to UDP 47823) with the same text,
unicast to the probe's source. Outside the card it sends neither and ignores the probe.

The local network learns, while the card is open: that a Grimoire device with this name is at this address
and port and is pairing now. A host that spoofs an announcement can at most offer itself as a pairing
target; the comparison of the number defeats it (section 5.6). The computer shows each candidate with its
address.

### 4.2 Finding a paired Kindle

A paired computer that has lost the Kindle's address (a new lease, say) sends, by broadcast and to the last
known address, UDP port 47823:

```
GRIMOIRE-LINK-FIND/1 <hex r> <hex t>
```

where `r` is 16 fresh random bytes and `t = HMAC(K_find, "grimoire-link/1 find" || r)[0..16]`, with
`K_find = HKDF(LTK, peer_id, "grimoire-link/1 find key", 32)` (LTK and peer_id from section 5.3).

The Kindle, while its row is on and it is awake, checks `t` against the find key of each paired computer
(constant time, all of them). On a match it answers, unicast to the probe's source address and port:

```
GRIMOIRE-LINK-HERE/1 <port in decimal> <hex a>
```

with `a = HMAC(K_find, "grimoire-link/1 here" || r || u16be(port))[0..16]`. The computer checks `a`, then
starts a session with that address (section 7), which authenticates the Kindle again.

The Kindle answers at most 4 find probes a second in all, refuses an `r` it has seen among the last 64, and
ignores any datagram over 512 bytes. The answer is shorter than the probe, so the Kindle never amplifies
traffic. It sends nothing by broadcast outside the pairing card.

The local network learns from finds: that some host looks for something with this prefix, and that a host
answered with a port. The tags are not linkable to a peer without its key.

## 5. Pairing

### 5.1 The pairing card

- The user opens the card from Settings, under the Link to Napture row (Pair a computer). Nothing else
  opens it, and no request can.
- The card accepts **one pairing attempt**. The attempt ends, and the card stops accepting pairing requests,
  on: the user's Cancel or close; a mismatch (a commitment, a key or a MAC that does not check); a second
  `begin`; a cancel from the computer; 120 s after the card opened; sleep; the row going off; a failure to
  store. A new attempt needs the card opened again.
- The card makes, when it opens, the attempt's X25519 secret `k_K` and 32-byte random `N_K`. They never
  leave the card's memory except as `pk_K = pub(k_K)` and `N_K` in the answer to `begin`, and they are
  erased when the attempt ends.
- **The number is drawn on the card and nowhere else**: never in a toast, a notice, a log line, an HTTP
  answer or Live view. While the card is up, Live view's state is `LIVE_PAIRING` (nothing of the screen is
  streamed), as for Share's pairing card. The card shows the number and the computer's name together, only
  after a valid reveal, and says to confirm only if the computer shows the same number.
- The number is not a secret (anyone who saw the messages can compute it). It is shown only on the two
  screens so that the comparison stays the user's own act.
- With the card closed, every pairing route answers `403 no-card` and changes nothing.

### 5.2 Messages

All pairing routes are `POST`, `Content-Type: application/json`, body at most 1024 bytes, answer JSON.
`ps` is the pairing session id, 16 random bytes the Kindle makes at `begin`.

**P1. `POST /link/v1/pair/begin`** (the computer, first):

```json
{"v": 1, "id": "<id_C, 32 hex>", "name": "<name_C>", "pub": "<pk_C, 64 hex>", "commit": "<64 hex>"}
```

where `pk_C = pub(k_C)` for a fresh secret `k_C`, `N_C` is 32 fresh random bytes, and
`commit = H("grimoire-link/1 commit" || pk_C || N_C)`. `N_C` is not sent.

The Kindle checks: the card is open and no attempt has begun (else, if an attempt has begun, it ends the
attempt as "another computer" and answers `409 busy`); `v` is 1; every field is well formed. It keeps
`id_C`, `name_C`, `pk_C` and `commit`, and answers:

```json
{"v": 1, "ps": "<32 hex>", "id": "<id_K>", "name": "<name_K>", "pub": "<pk_K>", "random": "<N_K, 64 hex>"}
```

**P3. `POST /link/v1/pair/reveal`** (the computer, only after it has a well-formed answer to its P1):

```json
{"ps": "<ps>", "random": "<N_C, 64 hex>"}
```

The Kindle checks `ps`, that it has answered P1 and not yet taken a reveal, and that
`H("grimoire-link/1 commit" || pk_C || N_C)` equals `commit` (constant time). A failure ends the attempt
(`403 commit`). Then it computes the transcript, the number and the keys (section 5.3); an all-zero
X25519 result ends the attempt (`403 key`). It shows the number and answers `{"state": "compare"}`.

**P4. `POST /link/v1/pair/confirm`** (the computer, only after its user pressed Confirm):

```json
{"ps": "<ps>", "mac": "<mac_C, 64 hex>"}
```

The Kindle checks `mac_C` (constant time); a wrong one ends the attempt (`403 mac`). If its own user has
already confirmed, it stores the pairing (section 6.1) and answers `{"state": "done", "mac": "<mac_K>"}`.
Otherwise it remembers the computer's confirmation and answers `{"state": "waiting"}`.

**P5. `POST /link/v1/pair/status`** (the computer, after P3, at most every 500 ms):

```json
{"ps": "<ps>"}
```

Answers `{"state": "compare"}` (the computer has not confirmed), `{"state": "waiting"}` (the computer
confirmed, the Kindle's user has not), or `{"state": "done", "mac": "<mac_K>"}`.

**`POST /link/v1/pair/cancel`** (the computer's user cancelled): `{"ps": "<ps>"}`. Ends the attempt;
answers `{"state": "cancelled"}`.

After an attempt has ended without a pairing, every pairing route with its `ps` answers `410` with the
reason (`cancelled`, `mismatch`, `timeout`, `busy`, `asleep`, `off`, `storage`). After it ended with a
pairing, P4 and P5 keep answering `done` with `mac_K` until the card closes (at most 30 s later), so that a
computer that missed the answer can ask again.

The Kindle releases `mac_K` only after its user confirmed, a valid `mac_C` arrived, and the pairing is
stored durably. A computer that holds a valid `mac_K` therefore knows the Kindle kept the pairing.

### 5.3 Derivations

```
T     = lp("grimoire-link/1 pair") || lp(u8(1)) || lp(id_K) || lp(name_K) || lp(id_C) || lp(name_C)
        || lp(pk_K) || lp(pk_C) || lp(N_K) || lp(N_C)
th    = H(T)
number = u64be(H("grimoire-link/1 number" || th)[0..8]) mod 1000000      6 digits, zeros kept: "012 345"

DH    = X25519(k_K, pk_C) = X25519(k_C, pk_K)                              refused if all zero
K_pc  = HKDF(DH, th, "grimoire-link/1 pair confirm key", 32)
LTK   = HKDF(DH, th, "grimoire-link/1 link key", 32)                       the long-term key
peer_id = HKDF(DH, th, "grimoire-link/1 peer id", 16)
mac_C = HMAC(K_pc, "grimoire-link/1 computer confirms" || th)
mac_K = HMAC(K_pc, "grimoire-link/1 kindle confirms" || th)
```

Names in T are the bytes as sent (section 3). The ids, keys and randoms are the raw bytes.

### 5.4 The order each side enforces

The computer:

1. Makes fresh `k_C` and `N_C` for each attempt, and never reuses them.
2. Sends P1, and waits for its answer.
3. Sends P3 (revealing `N_C`) only after a well-formed answer to that P1, and only to its `ps`. It never
   reveals `N_C` to anything else, and an error discards the attempt.
4. Computes the number and shows it only after P3 succeeds, asking whether the Kindle shows the same number.
5. Sends P4 only after its user pressed Confirm. Cancel sends the cancel route and discards the attempt.
6. Stores the pairing only after its user's Confirm and a `mac_K` that checks.

The Kindle:

1. Accepts P1 only with its card open and no attempt begun; a second P1 ends the attempt.
2. Reveals `pk_K` and `N_K` only in the answer to the one P1 it accepted, after it holds `commit`.
3. Accepts one reveal, and checks it against the commitment before computing anything from it.
4. Shows the number only after a valid reveal; takes Confirm only while the number is shown.
5. Stores the pairing only after its user's Confirm and a valid `mac_C`, and releases `mac_K` only after the
   store.

### 5.5 Storing

Each side keeps, for this pairing: `LTK`, `peer_id`, the other side's device id and name, and the date of
pairing (display only). Everything else (`k_K`, `k_C`, `N_K`, `N_C`, `DH`, `K_pc`) is erased when the
attempt ends. A computer already paired with this Kindle replaces the older pairing only after the new one
is complete; the Kindle replaces an older entry with the same computer device id once the new pairing is
stored.

### 5.6 Security argument

The goal: if the user confirms matching numbers on both screens, the two sides share an LTK that no third
party knows, and each side holds the other's real name and device id.

A passive observer sees `pk_C`, `pk_K` and everything else in clear, but not `k_C`, `k_K` or `DH`, so it
cannot compute `K_pc` or `LTK` (the X25519 assumption).

An active attacker M between the computer C and the Kindle K must replace at least one public key to learn
an LTK (if it relays both keys unchanged, C and K share a DH M cannot compute). Then the transcript C hashes,
`T_C`, differs from the one K hashes, `T_K`. M succeeds only if `number(T_C) = number(T_K)`. Each transcript
contains one random M cannot predict at the time it must fix its own inputs to that leg:

- On the C leg, M must send its key and random (the answer to C's P1) before C reveals `N_C` (rule C3), and
  C's commitment hides `N_C` (32 random bytes behind SHA-256). So `T_C`, once complete, contains a value M
  chose its inputs without knowing.
- On the K leg, M must commit to its key and random (its P1 to K) before K reveals `N_K` (rule K2), and the
  commitment binds M to them (collision resistance of SHA-256): M can only open it one way. K picks `N_K`
  fresh after it holds the commitment.

Whichever leg M completes first, the other leg's number is then the output of SHA-256 on an input that
includes a fresh 256-bit random M did not know when it fixed its own part of that transcript. With SHA-256
modelled as a random function, `Pr[number(T_C) = number(T_K)] <= 1/10^6` (the reduction of a 64-bit value
mod 10^6 adds a bias under 10^-13). M cannot try twice within one attempt: K takes one P1 and one reveal per
card opening, and C reveals `N_C` once per attempt. Each attempt needs the user to open the card on the
Kindle and start pairing on the computer, and a failed attempt shows the user two different numbers.

What the comparison does not cover: a user who confirms on the Kindle without a matching number on the
computer pairs whatever computer sent the accepted P1. The card's wording, and showing the number only
beside its question, are there for that.

The confirm MACs prove that both sides derived the same `K_pc` (so the same `th` and `DH`) before either
stores anything, and make each side's store depend on the other user's Confirm. Names and device ids are in
`T`, so a match of the numbers authenticates them too.

## 6. Keys and peers

### 6.1 On the Kindle

- Folder: `<state_base>/link/`, where `state_base` is Grimoire's private state folder (`userfonts.rs`
  `state_base()`: `/var/local/grimoire` on the Kindle; on other builds, the folder the `GRIMOIRE_STATE`
  variable names). Made with mode
  0700, opened without following links, and checked to be Grimoire's own and writable by no one else
  (`own_dir`), as the font verdicts' folder is. Nothing of the link is kept under the storage USB exposes,
  so device backups of that storage carry no keys.
- A build with no `state_base` (the variable unset off the Kindle) has no link: the row is hidden and every
  link route answers `403 off`.
- File: `<state_base>/link/peers`, mode 0600, written atomically: a new file made with
  `O_CREAT | O_EXCL | O_NOFOLLOW` and mode 0600, written, `fsync`ed, renamed over the old one, and the
  folder `fsync`ed. A file whose mode or owner is wrong, or that does not read, is not used (the link
  reports it and pairs nothing until it is fixed or forgotten all).
- Format (internal, this side only):

```
grimoire-link-peers 1
device <id_K hex>
peer <peer_id hex> <LTK hex> <id_C hex> <paired unix s> <last seen unix s> <name, hex of its UTF-8>
```

- At most 8 peers. The card refuses to open when 8 are paired (the user forgets one first).
- Dates are for display only. No decision of the protocol reads a clock.

### 6.2 On the computer

The LTK is encrypted with the operating system's key store (Electron `safeStorage`) before it is written
anywhere; the settings hold only the encrypted value. A computer that has no key store refuses to pair
(section 15). Ephemeral secrets and session keys never leave memory.

### 6.3 The peer list

Each Kindle entry shows: the computer's name, when it paired, when it was last in a session (or never), and
whether it is in a session now. The peer id is the entry's identity.

### 6.4 Forget, forget all, and the row

- **Forget** removes the peer's entry (the file rewritten atomically, the key erased from memory) and ends
  its sessions at once: their connections close and their render and viewer children stop.
- **Forget all** does the same for every peer.
- **The row going off** ends every session, closes the pairing card (the attempt ends as `off`) and any PDF
  question, stops discovery and finds, and makes every link route answer `403 off`. **It keeps the keys**:
  turning the row on again lets paired computers start sessions again. The list of paired computers with
  Forget and Forget all stays reachable under the row while it is off.
- **Unpair from the computer** (`/link/v1/unpair`, section 9.10) is Forget for that peer, asked by the peer
  itself.

## 7. Sessions

### 7.1 Start

**Start request: `POST /link/v1/session/start`** (plain JSON, body at most 1024 bytes):

```json
{"v": 1, "peer": "<peer_id, 32 hex>", "random": "<nc, 64 hex>", "pub": "<E_C, 64 hex>"}
```

`nc` is 32 fresh random bytes and `E_C = pub(e_C)` for a fresh secret `e_C`.

The Kindle looks the peer up (unknown: `403 unknown-peer`), makes 32 random bytes `ns` and a fresh secret
`e_K`, computes the session (section 7.2; an all-zero ephemeral result: `403 key`), keeps it as half-open,
and answers (the start answer):

```json
{"v": 1, "sid": "<sid, 32 hex>", "random": "<ns, 64 hex>", "pub": "<E_K, 64 hex>", "mac": "<mac_sK, 64 hex>"}
```

The computer computes the same values, checks that `sid` equals its own, and checks `mac_sK` (constant
time). A failure discards the attempt; it never uses a session it could not verify.

**Confirm: `POST /link/v1/session/confirm`**:

```json
{"sid": "<sid>", "mac": "<mac_sC, 64 hex>"}
```

The Kindle checks `mac_sC` against the half-open session with that `sid` (unknown or expired:
`401 no-session`; wrong MAC: `403 mac`, and the half-open session goes). On success the session is live,
the peer's last-seen date is updated, any older live session of the same peer ends, and it answers
`{"ok": true}`. `e_K` and `e_C` are erased as soon as the keys are derived.

### 7.2 Derivations

```
Ts      = lp("grimoire-link/1 session") || lp(u8(1)) || lp(peer_id) || lp(nc) || lp(ns) || lp(E_C) || lp(E_K)
ths     = H(Ts)
DH_e    = X25519(e_K, E_C) = X25519(e_C, E_K)                              refused if all zero
IKM_s   = LTK || DH_e
sid     = HKDF(IKM_s, ths, "grimoire-link/1 session id", 16)
K_c2k   = HKDF(IKM_s, ths, "grimoire-link/1 computer to kindle", 32)
K_k2c   = HKDF(IKM_s, ths, "grimoire-link/1 kindle to computer", 32)
K_sc    = HKDF(IKM_s, ths, "grimoire-link/1 session confirm key", 32)
mac_sK  = HMAC(K_sc, "grimoire-link/1 kindle session" || ths)
mac_sC  = HMAC(K_sc, "grimoire-link/1 computer session" || ths)
```

### 7.3 Rules

- At most 4 half-open sessions, each kept 10 s; a fifth start request drops the oldest. A half-open session carries
  no rights: only a confirm uses it.
- At most one live session per peer, so at most 8 in all.
- Every session lives in memory only. It ends on: the Kindle going to sleep; 10 minutes with no request
  accepted and no answer held or streaming; Forget or Forget all of its peer; the row going off; a newer
  live session of the same peer; its request counter reaching 2^32 - 1; `/link/v1/session/end`; Grimoire
  exiting. When a session ends, its keys are erased and every connection and child that belongs to it is
  closed or stopped.
- After an end, the computer's next sealed request gets `401 no-session` and the computer starts a new
  session. It never resumes an old one.

### 7.4 Why no clock is needed

Freshness comes from the randoms and ephemeral keys of both ends. `mac_sK` covers the computer's fresh
`nc` and `E_C`, so a recorded start answer does not verify for a new start request; `mac_sC` covers the Kindle's
fresh `ns` and `E_K`, so a recorded confirm does not complete a new half-open session. Within a session, the counters of
section 8.2 refuse repeats. Both MACs are under `K_sc`, which needs the LTK: a party without it can neither
answer a start request nor complete a confirm. Because `IKM_s` includes `DH_e`, and `e_C` and `e_K` are erased at once, an LTK
taken from either side later does not decrypt sessions recorded before (an attacker holding the LTK can
still start new sessions until the pairing is forgotten).

## 8. Sealed messages

### 8.1 The HTTP request

Every operation of section 9 is a `POST` to its route with:

```
Content-Type: application/octet-stream
Content-Length: <the body's length>
X-Link-Session: <sid, 32 hex>
X-Link-Counter: <n, decimal, 1 to 4294967295, no leading zeros>
```

and the body a sealed body (8.3). Each of these headers must appear exactly once. A request with
`Transfer-Encoding`, a query string, a route spelled with escapes, or a `Content-Type` other than the
route's (`application/json` for the plain routes of sections 5 and 7, `application/octet-stream` for these)
is refused with a plain error. Those content types are not ones a web page may send to another origin
without a preflight, and the Kindle answers no preflight, so a page in a browser cannot send link requests.

The Kindle's answer to an accepted request is `200` with `Content-Type: application/octet-stream`,
`Cache-Control: no-store`, and a sealed body. `Content-Length` may be absent (the body then ends when the
connection closes; the last-record flag says whether it is whole). The answer's real outcome, success or
error, is inside the sealed body. A request that is not accepted gets a plain error (section 10).

### 8.2 Counters

- The computer numbers its requests in a session 1, 2, 3, ... and never uses a number twice in a session,
  even for a request that failed or never arrived. A retry is a new request with a new number. A computer
  that cannot be sure (it restarted, say) starts a new session.
- The Kindle keeps, per live session, the highest counter accepted `hi` and a 64-bit bitmap of the 64
  counters at and below it. It accepts `n` if `n > hi`, or if `hi - 64 < n <= hi` and `n` is not yet marked;
  it refuses any other `n` with `409 replay`. The window lets parallel requests arrive in any order (the
  computer keeps at most 32 requests in flight).
- The Kindle marks `n` only after the request's first record authenticated. A record that fails marks
  nothing, so unauthenticated traffic cannot use up counters.
- The answer to request `n` is sealed under the same `n` in the other direction. The Kindle seals at most
  one answer for each accepted `n`, and nothing for a refused one.

### 8.3 Records

A sealed body is one or more records:

```
record = u32be(L) || c        where c = AEAD(key, nonce, aad, p), L = len(c) = len(p) + 16

nonce  = u8(dir) || u8(last) || 0x00 0x00 || u32be(n) || u32be(i)
aad    = lp("grimoire-link/1 record") || lp(route)
```

- `key` is `K_c2k` for a request and `K_k2c` for an answer.
- `dir` is 1 for a request (computer to Kindle) and 2 for an answer (Kindle to computer). The key already
  differs by direction; the byte keeps the nonce spaces apart as well.
- `last` is 1 on the body's last record and 0 on every other.
- `n` is the request's counter; `i` is the record's index in the body, from 0.
- `route` is the request's path exactly as sent (for example `/link/v1/page`), for the request and its
  answer alike.
- A record's plaintext is 1 to 65536 bytes, except that the last record may be empty (to end a stream).
  So `16 <= L <= 65552`.

A body's plaintext is: record 0, the **head**, a JSON object of at most 1024 bytes (requests) or 8192 bytes
(answers); then the **data**, the concatenation of the plaintexts of records 1 onwards (none, for most
operations). Record boundaries in the data carry no meaning: a reader joins them, and takes data records of
any size the rule above allows. A sender normally fills data records to 65536 bytes (the vectors use short
ones to stay small). A body's wire length is `(4 + 16 + head) + sum over data records of (4 + 16 + len)`.

### 8.4 Opening a body

A receiver reads record by record and uses a record's plaintext only after it authenticated:

1. Fewer than 4 bytes left, or fewer than `L`: the body is **truncated**.
2. `L` under 16 or over 65552: refused (**length**).
3. Open with `last = 0`; if that fails, open with `last = 1`. (Exactly one can succeed: the flag is in the
   nonce.) If neither does: refused (**tag**).
4. A record opened with `last = 1` must end the body: any byte after it is refused (**trailing**). A body
   that ends without such a record is truncated.

A truncated or refused body is a failure as a whole: the receiver discards what it took from it (a partial
PDF goes, a partial image is not shown, a partial listing is not used). Live view's streams have no natural
end; a stream that stops without a last record is reported as interrupted.

### 8.5 What stays in the clear

Everything the link carries is sealed except the following, which a local network observer can see:

| In the clear | Why that is acceptable |
| --- | --- |
| The discovery datagrams of section 4 | They only say where to connect, and what the card announces is a device name. |
| The pairing and session-start messages (names, device ids, public keys, randoms, commitments, MACs, `ps`, `sid`, `peer_id`) | None is secret; their security rests on X25519, the commitment and the user's comparison, not on hiding them. |
| The route of each sealed request (which kind of operation: a page, the listing, Live view, a PDF offer) | It says what kind of thing happened, not what: which notebook, which page, which PDF and every content stay sealed. Hiding it would need every request to look alike, which buys little while sizes show the same. |
| `X-Link-Session`, `X-Link-Counter` | The receiver needs them before it can open anything. The session id links requests of one session (the TCP connections already do); the counter shows how many requests came. |
| Sizes and timing of requests and answers (and that an events wait answered, so roughly when the Library changed) | Hiding them needs padding and cover traffic, costly in battery and Wi-Fi on an e-ink device. Contents stay confidential. |
| HTTP status lines and plain errors | Plain errors carry a fixed code only. The computer treats them as hints (section 10). |

### 8.6 Why a nonce never repeats under a key

Each session has its own keys: `ths` contains four fresh values, so two sessions derive the same keys with
negligible probability. Within a session, a nonce is `(dir, last, n, i)` under the key of that direction:

- Requests: the computer uses each `n` once (8.2) and numbers its records `i = 0, 1, ...`.
- Answers: the Kindle seals only for an `n` it accepted, accepts each `n` at most once (the bitmap), seals one
  answer per accepted `n`, and numbers its records. When a render child or a Live view child writes an
  answer, the parent hands that child the sealer for `n` and never seals for `n` itself again (section 14).
- `last` takes one value per `(n, i)` in a body that is sent once.

The limits keep every key far inside ChaCha20-Poly1305's: at most 2^32 records of at most 64 KiB per body,
at most 2^32 bodies per key.

## 9. Operations

Every operation below is a sealed request (section 8) whose head is the JSON given; its answer's head is
`{"ok": true, ...}` or `{"ok": false, "error": "<code>"}` (codes in section 10). Unless an operation says
otherwise, a request has no data records and an answer has none. Any `/link/` path not listed here or in
sections 5 and 7 answers `404 not-found`. **There is no screenshot route**: the screen reaches a computer
only through Live view, with its privacy rules.

### 9.1 Library listing: `/link/v1/library`

Request head: `{}`. Answer head: `{"ok": true, "type": "application/json"}`, data: a JSON document:

```json
{"revision": "<at most 64 ASCII bytes>",
 "notebooks": [{"id": "...", "name": "...", "folder": "...", "pageCount": 12, "updatedAt": 1765238400}],
 "folders": [{"path": "...", "icon": "...", "picture": "..."}]}
```

`revision` is opaque and changes whenever the listing would. Names are text, shown escaped.

### 9.2 Cover: `/link/v1/cover`

Request head: `{"notebook": "<id>"}`. Answer head `{"ok": true, "type": "image/png"}`, data the PNG (the
stored thumbnail, else the first page rendered). Errors: `not-found`, `render-failed`. A render runs in a
render child (section 14).

### 9.3 Page: `/link/v1/page`

Request head: `{"notebook": "<id>", "page": <1-based>, "layer": "ink" | "paper"}` (`layer` optional: the
whole page when absent). Answer head `{"ok": true, "type": "image/png"}`, data the PNG, rendered as Share
renders pages, in a render child with Share's limits (two at a time, the others queued). Errors:
`not-found`, `bad-request`, `render-failed`.

### 9.4 Folder icon: `/link/v1/folder-icon`

Request head: `{"folder": "<the folder's path, as the listing gives it>"}`. Answer head
`{"ok": true, "type": "image/png"}`, data the PNG of the folder's card icon, drawn from built-in art. No file
is opened by a name from the request. Errors: `not-found`, `bad-request`.

### 9.5 Changes: `/link/v1/events`

Request head: `{"revision": "<the revision the computer has>"}`. The Kindle holds the answer until the
listing's revision differs from the one given, or 25 s pass, then answers
`{"ok": true, "revision": "<now>", "changed": true | false}`. At most one events request is held per
session; a newer one makes the Kindle answer the older at once with `"changed": false`. The computer sends
the next events request after each answer. (No change event is broadcast: the network learns of a change
only from the timing of this answer.)

### 9.6 PDF push, with consent

Nothing is written on the Kindle before its user says yes, and nothing is imported without that yes.

1. **Offer: `/link/v1/push/offer`.** Head: `{"name": "<file name, UTF-8, at most 1024 bytes>",
   "size": <bytes>}`, `size` from 5 to 67108864 (the import's limit for one PDF, `upload::UPLOAD_MAX`).
   The Kindle refuses (`busy`) while any other PDF is offered, asked about or coming in (from Share or any
   computer), refuses (`wait`) within 5 s after the last one ended however it ended, refuses `too-large` and
   `no-room` (the storage would keep less than its floor). Otherwise it shows a question, answers
   `{"ok": true, "transfer": "<32 hex>", "state": "asking"}`, and keeps the question up for at most 120 s.
   The question names the computer by its name from the peer list (not from the request), and shows the
   PDF's name (cleaned as Share's uploads are, `upload::upload_name`) and size, with Import and Decline.
2. **Status: `/link/v1/push/status`.** Head `{"transfer": "<id>"}`. Answer
   `{"ok": true, "state": "asking" | "accepted" | "declined" | "expired" | "cancelled" | "done" | "failed"}`.
   The computer asks every 1 s while the state is `asking`, and shows that it is waiting for the Kindle,
   with a Cancel.
3. **Body: `/link/v1/push/body`.** Only after `accepted`, within 30 s. Head `{"transfer": "<id>"}`; data the
   PDF's bytes, exactly `size` of them, starting with `%PDF-`. The Kindle opens each record as it comes and
   writes its plaintext into the upload's temporary file (Share's rules: one file, made afresh, removed on
   every way out), so it never holds the body whole. It refuses the body (and removes the file) if a record
   fails, if the data goes past `size`, if it ends short, if it does not start with `%PDF-`, if the storage
   fills, if nothing comes for 30 s, or if the whole body takes over 600 s. On a last record with exactly
   `size` bytes it moves the file into `import/` (Share's rename, which never replaces a file) and answers
   `{"ok": true, "state": "done", "name": "<the name kept>"}`. The import then reads it in its sandboxed
   worker, as any PDF copied in. While an accepted body comes in, the Kindle counts it as use (it does not
   doze), within those time limits.
4. **Cancel: `/link/v1/push/cancel`.** Head `{"transfer": "<id>"}`. Takes the question down, or ends an
   accepted transfer before or during its body; answers `{"ok": true, "state": "cancelled"}`.

Only the session that made an offer may ask about it, send its body or cancel it. Decline on the Kindle,
120 s without an answer, the session ending, sleep and the row going off all end the transfer; the computer
then shows that the PDF was not sent, and never offers it again by itself.

### 9.7 Live view: `/link/v1/live/start`, `/link/v1/live/tiles`, `/link/v1/live/pen`, `/link/v1/live/stop`

- **Start.** Head `{}`. Answer `{"ok": true, "state": "starting" | "on"}`. The Kindle starts Live view if it
  is not on (the main loop does it on its next tick), shows Live view's chip as it always does while Live view
  runs, and shows a toast naming the computer that watches (its peer-list name). The computer repeats start
  every 500 ms until `on`, for at most 10 s.
- **Tiles and pen.** Head `{}`. The answer's head is `{"ok": true}`, and its data is the byte stream
  Share's `GET /live/stream` (tiles) or `GET /live/pen` (pen) would carry: the frames of `rust/src/live.rs`
  (u32 length, u8 type, payload; types 1 to 9), in order. A frame may span records. The stream ends with
  the state frame `LIVE_BYE` and an empty last record when Live view stops, or by the connection closing
  when the session ends. A viewer child seals the stream (section 14). Two computers or browsers watch at
  most, as for Share; a computer's tiles and pen together count once.
- **Stop.** Head `{}`. Answer `{"ok": true}`. Live view stops on the next tick unless another viewer
  watches. It also stops 8 s after its last viewer left.
- Live view's privacy rules hold unchanged: while the Kindle shows a pairing card (Share's or the link's), its
  passcode, or any other screen Live view keeps private, the stream carries only the state frame and nothing
  of the screen.
- The link carries no input into the Kindle: Live view over the link is watch only.

### 9.8 Unpair: `/link/v1/unpair`

Head `{}`. The Kindle forgets this peer (section 6.4) and answers `{"ok": true}`; the session ends after the
answer is sent. The computer deletes its own copy of the pairing after a valid answer, and also when the
Kindle cannot be reached (telling its user to forget it on the Kindle as well).

### 9.9 End: `/link/v1/session/end`

Head `{}`. Answers `{"ok": true}`, then the session ends. The computer sends it when it closes the link.

## 10. Errors

**Plain errors** (not sealed, so not authenticated): status line and `{"error": "<code>"}`. The computer
treats every plain error as a hint about what to do next, never as proof: it never deletes a pairing, shows
a security warning, or changes a stored setting because of one.

| Status | Code | Meaning | The computer |
| --- | --- | --- | --- |
| 400 | `bad-request` | malformed JSON, field, header or body | fix and retry once; report |
| 400 | `bad-record` | the first record of a sealed request did not open | start a new session |
| 401 | `no-session` | no live session with that id | start a new session |
| 403 | `off` | the link row is off, or this build has no link | show that the link is off on the Kindle |
| 403 | `no-card` | a pairing route with no card open | ask the user to open the card on the Kindle |
| 403 | `unknown-peer` | a start request for a peer id the Kindle does not have | say the Kindle does not recognise this computer; offer to pair again; keep the stored pairing until the user decides |
| 403 | `commit`, `key`, `mac` | a pairing or session step did not check | discard the attempt; for pairing, say the attempt failed and to open the card again |
| 404 | `not-found` | no such route | report |
| 405 | `method` | not POST | report |
| 409 | `busy` | a pairing attempt is already under way | the attempt ended; open the card again |
| 409 | `replay` | the counter was used or is too old | start a new session |
| 410 | `cancelled`, `mismatch`, `timeout`, `asleep`, `off`, `storage`, `busy` | the pairing attempt ended, and why | say so; a new attempt needs the card again |
| 411 | `length` | no Content-Length, or Transfer-Encoding | report |
| 413 | `too-large` | a head or body over its limit | report |
| 415 | `type` | the wrong Content-Type | report |
| 503 | `full` | the Kindle has no connection free | retry after 1 s |

**Sealed errors** (authenticated): an answer head `{"ok": false, "error": "<code>"}`.

| Code | Meaning |
| --- | --- |
| `bad-request` | a head or data the operation does not take |
| `not-found` | no such notebook, page, folder or transfer |
| `busy` | another PDF is under way, or Live view has two viewers |
| `wait` | a PDF ended less than 5 s ago |
| `too-large` | over the PDF limit |
| `no-room` | the storage would keep less than its floor |
| `declined`, `expired`, `cancelled` | the transfer ended that way |
| `render-failed` | the image could not be made |
| `storage` | the Kindle could not write |
| `internal` | anything else |

## 11. Limits

| Item | Limit |
| --- | --- |
| Pairing card | 120 s from opening; one attempt; status polls at least 500 ms apart |
| Card after a pairing | answers P4 and P5 for at most 30 s more |
| Paired computers | 8 |
| Half-open sessions | 4, 10 s each |
| Live sessions | 1 per peer |
| Session idle | 10 minutes with no accepted request and nothing held or streaming |
| Counter | 1 to 2^32 - 1; window 64; at most 32 requests in flight |
| Plain JSON body | 1024 bytes |
| Sealed request head (record 0 plaintext) | 1024 bytes |
| Sealed answer head | 8192 bytes |
| HTTP request head | 2048 bytes |
| Record plaintext | 1 to 65536 bytes (the last may be empty) |
| Events wait | 25 s |
| PDF | 5 to 67108864 bytes; question 120 s; body to start 30 s after accepted; no stall over 30 s; whole body 600 s; 5 s quiet after any end |
| Names | 64 characters, 128 bytes (section 3); a PDF's name 1024 bytes in the offer |
| UDP | datagrams of at most 512 bytes; 4 find answers a second; 64 recent find randoms remembered |
| Live view | 2 viewers; start polled every 500 ms for at most 10 s |

## 12. Primitives and crates

### 12.1 The Kindle side

No primitive is written in this repository. The link uses:

| Crate | Version | Published | Age on 2026-12-08 | For |
| --- | --- | --- | --- | --- |
| sha2 | 0.11.1 | 2026-10-12 | 57 days | SHA-256 |
| hmac | 0.13.0 | 2026-03-29 | 254 days | HMAC-SHA256 |
| hkdf | 0.13.0 | 2026-03-30 | 253 days | HKDF-SHA256 |
| chacha20poly1305 | 0.11.0 | 2026-06-28 | 163 days | the AEAD |
| x25519-dalek | 3.0.0 | 2026-07-06 | 155 days | X25519 (the free function `x25519`, default features off) |
| subtle | 2.6.1 | 2024-06-24 | 897 days | constant-time comparison |

They bring, with the lock pinned where the newest release is under two weeks old: block-buffer 0.12.1
(0.12.2 is from 2026-12-07), ctutils 0.4.8 (0.4.9 is from 2026-12-06), curve25519-dalek 5.1.0
(2026-11-29: **two weeks old on 2026-12-13**), and aead 0.6.1, chacha20 0.10.2, poly1305 0.9.1,
cipher 0.5.2, universal-hash 0.6.1, crypto-common 0.2.2, digest 0.11.3, inout 0.2.6, hybrid-array 0.4.15,
typenum 1.20.1, cmov 0.5.4, cpufeatures 0.3.1, rand_core 0.10.1, fiat-crypto 0.3.0 and build-time crates,
all over two weeks old. sha2 0.11.3 (2026-11-30, under two weeks; 0.11.2 is yanked) fixes backends for
big-endian aarch64, an explicitly selected aarch64 backend and 32-bit RISC-V, none of which a Grimoire
target uses. On the armv7 target the graph compiles no SIMD or fiat backend. x25519-dalek's default
features are off: that drops curve25519-dalek's precomputed basepoint tables (public keys are then made by
the slower generic multiplication, a few times per pairing or session) and keeps `zeroize`.

The link moves from x25519-dalek 2.0.1 (pinned now, with an advisory ignored in `deny.toml`) to 3.0.0 with
curve25519-dalek 5.1.0, which carries that advisory's fix. That move can land from 2026-12-13. With it,
`cargo deny check licenses bans sources advisories` (cargo-deny 0.20.2, the CI's) passes on this tree with
no new skip, and the ignore leaves `deny.toml`. Keeping 2.0.1 instead would need `deny.toml` to name
cpufeatures 0.2.17 and 0.3.1 as a duplicate (x86_64 and aarch64 graphs only).

Code the link replaces: its own HMAC-SHA256 and HKDF (written over `crate::sha256`), its SHA-256 of
bodies, and its byte comparison give way to the crates above. Its hex and base64 helpers are not
cryptography and may stay. `crate::sha256` stays for its other users; the link does not call it.

Binary size, measured: the stripped armv7 Kindle binary (`make kindle` flags, rustc 1.97.1, zig 0.16.0) with
every primitive above linked and exercised:

| Base | Before | After | Change |
| --- | --- | --- | --- |
| release/2.4.0 8be7c306 (no link) | 13,848,176 | 13,879,680 (all six crates) | +31,504 bytes |
| 448-napture-link-rel 7c4a2f0c (link with x25519-dalek 2.0.1) | 13,997,448 | 14,015,272 (RustCrypto crates added, x25519-dalek 2.0.1 kept) | +17,824 bytes |
| 448-napture-link-rel 7c4a2f0c | 13,997,448 | 13,987,592 (RustCrypto crates added, x25519-dalek 3.0.0 without default features) | -9,856 bytes |

(The base build reproduces the release gate's binary byte for byte, so the figures are exact for the
crates. The protocol code of this document is not in them; it replaces the link code now in the tree.)

### 12.2 The computer side

Node's built-in `crypto` only: `generateKeyPairSync('x25519')` and `diffieHellman` (public keys read and
made through JWK `{kty: 'OKP', crv: 'X25519', x}`), `createHash('sha256')`, `createHmac('sha256')`,
`hkdfSync('sha256', ...)`, `randomBytes`, `timingSafeEqual`, and **`crypto.webcrypto.subtle` for
ChaCha20-Poly1305**:

```js
const key = await crypto.webcrypto.subtle.importKey('raw-secret', k32, { name: 'ChaCha20-Poly1305' }, false, ['encrypt', 'decrypt']);
const sealed = await crypto.webcrypto.subtle.encrypt({ name: 'ChaCha20-Poly1305', iv: nonce12, additionalData: aad, tagLength: 128 }, key, plaintext);
// sealed = ciphertext || 16-byte tag; decrypt() takes the same and throws when the tag does not check
```

Electron's crypto is built on BoringSSL, and its `createCipheriv` has no `chacha20-poly1305` ("Unknown
cipher"); its WebCrypto has it. Checked: Electron 43.2.0 (Node 24.18.0) runs `check-vectors.mjs` with every
value agreeing. Napture runs the checker under its own Electron to confirm the same of its version. Node marks this WebCrypto
algorithm experimental (it prints a warning once), so the computer keeps the AEAD behind one function.

## 13. Test vectors

`docs/link-protocol/vectors.json` gives fixed inputs and every value derived from them:

- RFC anchors: X25519 (RFC 7748 6.1), three low-order public keys that must be refused, HMAC-SHA256
  (RFC 4231 case 2), HKDF-SHA256 (RFC 5869 A.1), ChaCha20-Poly1305 (RFC 8439 2.8.2).
- Pairing: both public keys, the commitment, the transcript and its hash, the number, the shared secret,
  the pairing confirm key, the LTK, the peer id, both confirm MACs, and the pairing messages.
- Session: both ephemeral public keys, the transcript and its hash, the ephemeral shared secret, `IKM_s`,
  the session id, both session keys, the session confirm key, both MACs, and the session messages.
- Bodies: a one-record request, a one-record answer, a three-record answer and a three-record request
  (every nonce, the associated data, every record and the body), and six that must fail: truncated at a
  record's edge (the last record dropped), truncated inside the last record, a bit flipped, two records
  swapped, a byte after the last record, and a body opened under another route.
- Find: the find key, both tags and both datagrams.

Run:

```
node docs/link-protocol/check-vectors.mjs
cd docs/link-protocol/rust-check && cargo run --locked --release -- check ../vectors.json
```

Both recompute every value from the inputs and compare. On 2026-12-08: the Rust check 115 values agree;
Node 26.13.0 121 values agree (WebCrypto, every record also sealed by `createCipheriv` and compared);
Electron 43.2.0 as Node 121 values agree. A value changed in a copy of the file makes both fail.
`rust-check generate` writes the file from its fixed inputs. When the link is implemented, a test in
`rust/tests/` runs the same file against the app's own functions.

## 14. Rust API contract

What the other parts of the Kindle side code against. Names are final for this phase; bodies come with the
implementation. All link state lives on the main thread; nothing here starts a thread (discovery included).
No function below logs a number, a key, a random, a MAC, a session or peer id, a device id, a computer's
name or a PDF's name.

### 14.1 For the UI lane (`rust/src/link.rs`)

```rust
/// A paired computer's id (LINK-PROTOCOL.md 5.3). Not secret; the identity of a peer-list entry.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PeerId(pub [u8; 16]);

/// Whether this build can keep link keys: it has Grimoire's private state folder. When false the Settings row
/// is hidden and the calls below refuse or answer empty.
pub fn link_available() -> bool;

/// The Settings row (Link to Napture). Off ends every session, closes the pairing card (Failed(Off)) and any
/// PDF question, and stops discovery; the keys stay until Forget or Forget all.
pub fn link_set_enabled(on: bool);
pub fn link_enabled() -> bool;

/// Why the pairing card did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairRefusal {
    /// no private state folder in this build
    Unavailable,
    /// the row is off
    Off,
    /// 8 computers are paired: forget one first
    Full,
    /// the peer file could not be read or is not Grimoire's own
    Storage,
}

/// The user opened the pairing card. Makes the attempt's ephemeral key and random, sets Live view's state to
/// LIVE_PAIRING, and calls linkfind::pairing_window(true). The card closes itself after 120 s.
pub fn pair_card_open(now_ms: u32) -> Result<(), PairRefusal>;

/// Where the attempt is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairPhase {
    /// no card
    Closed,
    /// open, no valid reveal yet ("Waiting for the computer")
    Waiting,
    /// the number is shown: the user compares, then Confirm or Cancel
    Comparing,
    /// the user confirmed here; the computer has not yet
    ConfirmedHere,
    /// stored; the card says which computer, and closes after 30 s or when closed
    Paired,
    /// ended without a pairing; the card says why until it is closed
    Failed(PairFailure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairFailure {
    /// Cancel or close on the Kindle
    Cancelled,
    /// the computer cancelled
    CancelledOnComputer,
    /// a commitment, key or MAC did not check
    Mismatch,
    /// 120 s passed
    Timeout,
    /// a second computer tried to pair during the attempt
    AnotherComputer,
    Asleep,
    Off,
    /// the pairing could not be written
    Storage,
}

/// The 6-digit number. Its Debug never shows the digits, so a log line cannot carry it by accident.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PairNumber(u32);
impl PairNumber {
    /// "123 456"
    pub fn text(&self) -> String;
}
impl std::fmt::Debug for PairNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result; // "PairNumber(..)"
}

/// The card, as it is to be drawn now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairCard {
    pub phase: PairPhase,
    /// Some in Comparing and ConfirmedHere only
    pub number: Option<PairNumber>,
    /// the computer's name as it sent it (section 3 rules hold), with the number and on Paired
    pub computer: Option<String>,
    /// until the card closes itself
    pub left_ms: u32,
}

/// The card's state; called on every frame the card is up. It also ends the attempt on time.
pub fn pair_card(now_ms: u32) -> PairCard;
/// Confirm on the Kindle. Taken only in Comparing; false otherwise.
pub fn pair_confirm(now_ms: u32) -> bool;
/// Cancel (the numbers differ, or the user changed their mind): the attempt ends as Cancelled.
pub fn pair_cancel();
/// The card is closed: an attempt under way ends as Cancelled, Live view's state returns to LIVE_AWAKE, and
/// linkfind::pairing_window(false) is called.
pub fn pair_card_close();

/// A paired computer, for the Paired computers list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerInfo {
    pub id: PeerId,
    pub name: String,
    /// unix seconds, for display only
    pub paired_s: i64,
    /// unix seconds of the last session start, 0 for never; display only
    pub last_seen_s: i64,
    /// a session is live now
    pub in_session: bool,
}

/// The paired computers, oldest pairing first.
pub fn peers() -> Vec<PeerInfo>;
/// Forget one: its entry and key go, its sessions end now. False when no such peer (or the file could not be
/// written, in which case nothing changed).
pub fn forget(id: PeerId) -> bool;
/// Forget every computer; the number forgotten.
pub fn forget_all() -> usize;

/// The PDF a paired computer offers, while the Kindle asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushQuestion {
    /// one number per question, so the screen knows a new question from the one it shows
    pub serial: u32,
    /// the PDF's name, cleaned (upload::upload_name)
    pub name: String,
    pub size: u64,
    pub peer: PeerId,
    /// the computer's name from the peer list
    pub peer_name: String,
    /// until the question expires (120 s)
    pub left_ms: u32,
}

/// The question to show now, if any.
pub fn push_question(now_ms: u32) -> Option<PushQuestion>;
/// Import (true) or Decline (false) for that question. False when the question is no longer the current one.
pub fn push_answer(serial: u32, accept: bool, now_ms: u32) -> bool;

/// What the UI should say once (a toast). Never the number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkNotice {
    /// a computer started watching Live view
    Watching { peer_name: String },
    /// a pushed PDF went into import/
    PushKept { name: String },
    /// an accepted PDF did not arrive whole; nothing kept
    PushFailed,
}
pub fn take_notice() -> Option<LinkNotice>;
```

### 14.2 For the SERVER lane

**The dispatch entry** (`rust/src/linkhttp.rs`, a child module of httpd.rs):

```rust
/// Bytes of body a short /link request may have (a plain JSON body, or a sealed body of one record).
pub(super) const LINK_SHORT_MAX: usize = 1100;
/// Bytes of head a /link request may have.
pub(super) const LINK_HEAD_MAX: usize = 2048;

/// What httpd.rs does next with a /link connection.
pub(super) enum LinkStep {
    /// The whole answer is in the connection's out buffer: write it and close, as any route.
    Answered,
    /// Hold the connection (an events wait): call link_held on every poll until it returns true, and
    /// link_conn_gone if the computer hangs up first.
    Held,
    /// A sealed PDF body follows: start the upload with link_push_start (httpd.rs).
    Push(LinkPushStart),
    /// A render: queue it as Share's renders are (two children at a time, oldest first); in the child, call
    /// link_render, which writes the whole answer.
    Render(LinkRender),
    /// Live view: hand the connection to a viewer child of this kind (live_take_viewer_sealed), which seals
    /// every byte it sends with the sealer.
    Live(LiveKind, LinkSealer, SessionTag),
}

/// The one entry for every request whose path starts with "/link/". httpd.rs calls it, for POST only (any
/// other method answers 405 here), after host_ok and the one-spelling rule, once the head is in (at most
/// LINK_HEAD_MAX) and, when Content-Length is at most LINK_SHORT_MAX, the whole body too; for a longer body
/// (only /link/v1/push/body), once the head and the first LINK_SHORT_MAX bytes of body are in. The request is
/// read from the connection's buffer. Plain errors and sealed answers are both written here.
pub(super) fn link_request(c: usize, now_ms: u32) -> LinkStep;

/// A held connection, polled: true once its answer is in the out buffer.
pub(super) fn link_held(c: usize, now_ms: u32) -> bool;
/// The connection went away (hang-up, timeout, server stop) while held or receiving a push.
pub(super) fn link_conn_gone(c: usize);
/// The session a /link connection belongs to (None for the plain routes).
pub(super) fn link_conn_tag(c: usize) -> Option<SessionTag>;

/// A queued render: the job (cover or page), the sealer for its request's counter, its session tag. httpd
/// keeps it with the queued connection; whoever runs it owns the sealer, and the parent never seals for that
/// counter again.
pub(super) struct LinkRender { /* the job, its sealer, its session tag */ }
/// Runs a render and writes its whole sealed answer into connection c's out buffer, as route does. httpd calls
/// it where it would call route for a queued render: in the render child (serve_in_child), or in the process
/// when fork fails. False when the answer is a sealed error.
pub(super) fn link_render(c: usize, job: LinkRender) -> bool;
impl LinkRender {
    pub(super) fn tag(&self) -> SessionTag;
}
```

**Sealing and opening** (`rust/src/link.rs`), the two types children and the upload use:

```rust
/// One live session's identity for the process's lifetime (never reused). httpd keeps it beside every
/// connection, held answer, upload and child it serves for a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionTag(u64);

/// Seals one answer: the session's Kindle-to-computer key, the request's counter and route, the next record
/// index. Moved to whoever writes the answer; erases its key when dropped.
pub struct LinkSealer { /* key, counter, route, next index, whether the last record was sealed */ }
impl LinkSealer {
    /// One record of 1..=65536 bytes, not last: its 4-byte length and the sealed bytes, appended to `out`.
    pub fn record(&mut self, data: &[u8], out: &mut Vec<u8>);
    /// `data` of any length, cut into records of at most 65536 bytes, none last.
    pub fn records(&mut self, data: &[u8], out: &mut Vec<u8>);
    /// The last record (empty data allowed). After it the sealer seals nothing.
    pub fn last(&mut self, data: &[u8], out: &mut Vec<u8>);
}

/// Opens a sealed request body as its bytes come, record by record, never holding more than one record.
pub struct LinkOpener { /* key, counter, route, next index, a partial record */ }
pub enum Opened {
    /// more records are expected
    More,
    /// the last record came; the body is whole
    Done,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenError {
    Truncated,
    Length,
    Tag,
    Trailing,
}
impl LinkOpener {
    /// Feeds bytes from the connection; appends the plaintext of every record that authenticated to `plain`.
    pub fn feed(&mut self, wire: &[u8], plain: &mut Vec<u8>) -> Result<Opened, OpenError>;
    /// The connection's Content-Length is used up: Err(Truncated) unless the last record came.
    pub fn end(&self) -> Result<(), OpenError>;
}
```

**Session registry hooks** (`rust/src/link.rs`):

```rust
/// Whether the session behind a tag is still live. httpd checks it on every poll for every connection, held
/// answer, upload and child it keeps for a session, and closes or stops those whose session ended.
pub fn session_alive(tag: SessionTag) -> bool;
/// The Kindle goes to sleep: every session ends, the pairing card closes (Failed(Asleep)), a PDF question or
/// transfer ends, and the UDP socket is no longer wanted.
pub fn link_on_sleep();
// The row going off: link_set_enabled(false). Forget: forget, forget_all (14.1). Each ends sessions the same way.
```

**Discovery** (`rust/src/link.rs` keeps the datagrams, which need keys; `rust/src/linkfind.rs` owns the
socket):

```rust
// In linkfind.rs, implemented by the SERVER lane:
/// The pairing card opened (true) or closed (false). While open, broadcast link::announcement every 2 s and
/// answer card probes; while closed, broadcast nothing. Called by link.rs only.
pub(crate) fn pairing_window(open: bool);

// In link.rs:
/// Whether the UDP socket on 47823 should be open: the row on, the Kindle awake, the build able. The socket is
/// non-blocking and polled by the main loop beside the server's (no thread).
pub(crate) fn udp_wanted() -> bool;
/// The card announcement (section 4.1), Some only while the card is open.
pub(crate) fn announcement(port: u16) -> Option<Vec<u8>>;
/// The answer to a datagram that came to 47823, to be sent to its source: a card probe while the card is open,
/// or a find probe from a paired computer (section 4.2). None for anything else. Applies the rate limits.
pub(crate) fn udp_answer(datagram: &[u8], now_ms: u32, port: u16) -> Option<Vec<u8>>;
```

`library_event_messages()` and the UDP change events go: changes reach the computer through
`/link/v1/events`.

**Live view** (the app's tick, and live.rs):

```rust
// In link.rs:
pub enum LiveAsk {
    Nothing,
    /// start Live view's streams (no Share screen) and show its chip
    Start,
    /// stop them (the computer let go, or no link viewer for 8 s); Share's own viewers keep it on
    Stop,
}
/// Called on every tick while the row is on: what the app does with Live view for the link.
pub fn live_tick(live_on: bool, link_viewers: i32, now_ms: u32) -> LiveAsk;

// In live.rs, built by the SERVER lane:
/// As live_take_viewer / live_take_pen_viewer, for a link connection: the viewer child writes the plain HTTP
/// head, then every frame through the sealer (record 0 is {"ok":true}), and the LIVE_BYE frame and the last
/// record when Live view stops.
pub fn live_take_viewer_sealed(fd: i32, kind: LiveKind, sealer: LinkSealer) -> bool;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveKind { Tiles, Pen }
```

**The PDF push in httpd.rs** (the upload machinery stays SERVER's; these are the hooks it gains):

```rust
// In linkhttp.rs (mine), handed to httpd by LinkStep::Push:
pub(super) struct LinkPushStart {
    /// the PDF's bytes expected (the accepted offer's size)
    pub size: u64,
    /// the name to keep it under (cleaned)
    pub name: String,
    /// bytes of body still to come on the connection after what was already read
    pub wire_left: u64,
    /// body bytes already read after record 0 (to feed first)
    pub rest: Vec<u8>,
    /// opens records 1.. of the body
    pub opener: LinkOpener,
    /// seals the answer
    pub sealer: LinkSealer,
    pub tag: SessionTag,
}
/// The push ended: writes the sealed answer into c's out buffer (Ok: the name kept; Err: the error code), and
/// tells link.rs the transfer's end (state done or failed, notice, quiet time).
pub(super) fn link_push_done(c: usize, sealer: LinkSealer, result: Result<String, &'static str>);

// In httpd.rs (SERVER builds):
/// Starts the upload for an accepted push: busy and room checked again, Part made, Upload in Receiving with
/// the opener in place of the hash, the body's wire length counted apart from the PDF's length, the connection
/// in Body, `rest` fed. On a refusal it calls link_push_done with the error.
fn link_push_start(c: usize, p: LinkPushStart);
// body_take, for a link upload: wire bytes go through opener.feed; the plaintext goes through the existing
// %PDF- check and Part write; a feed error, plaintext past `size`, the wire length used up without Done
// (opener.end()), a stall or the body time ends it with link_push_done(Err(..)) and upload_drop; Done with
// exactly `size` bytes commits the Part into import/, rescans, and calls link_push_done(Ok(name)).
/// Whether Share's upload (any state) is under way: a link offer is refused as busy then.
pub fn httpd_upload_busy() -> bool;
/// Whether a send ended less than UPLOAD_QUIET_MS ago (Share's or the link's).
pub fn httpd_upload_quiet(now_ms: u32) -> bool;
/// A link transfer ended (however it ended): starts the quiet time.
pub fn httpd_upload_ended(now_ms: u32);
// And route_upload refuses a Share upload (409) while link::push_pending() is true:
pub fn push_pending() -> bool; // in link.rs: a question is up, or an accepted transfer waits for or receives its body
```

**What httpd.rs drops:** `route_link_send`, `LinkUpload`'s hash, the GET `/link/*` routes and the query-borne
pairing, and every call into the old pairing, signature, mirror and live-ask functions. The request log
shows a /link request's route only.

## 15. Checklist for Napture

What the computer side changes to speak this protocol, and why. Everything here follows from the sections
above; the test vectors check the formulas.

**Pairing**

- [ ] Start pairing only from a Kindle that announces an open pairing card (section 4.1). Show each
  candidate's name and address, and tell the user to open the card on the Kindle first. Why: the Kindle
  takes pairing requests only while its user has the card open.
- [ ] Never ask the user to type a code. Show the 6-digit number large, ask "Does the Kindle show the same
  number?", and offer Confirm and Cancel. Why: the comparison of the number is what authenticates the
  pairing.
- [ ] Follow the message order of section 5.4 exactly: fresh key and random per attempt; commit before
  anything else; reveal only after the Kindle's answer to that commit; confirm only after the user's
  Confirm; keep the pairing only after the Kindle's MAC checks. Why: the order is what limits a machine in
  the middle to one guess in a million.
- [ ] Clean the computer's name to the rules of section 3 before sending it, and show the Kindle's name as
  text. Why: both sides must hash the same bytes, and names come from the network.
- [ ] Drop the old pairing scheme and every key it stored; old pairings are not carried over. Why: they were
  made without the comparison, and the old routes are gone.

**Keys and storage**

- [ ] Encrypt each long-term key with Electron `safeStorage` before writing it; keep only the encrypted value
  in settings. Refuse to pair when `safeStorage.isEncryptionAvailable()` is false, or on Linux when
  `safeStorage.getSelectedStorageBackend()` is `basic_text`. Why: settings files are readable by anything
  running as the user and end up in backups.
- [ ] Keep ephemeral secrets, randoms and session keys in memory only, and overwrite buffers when done (best
  effort). Why: a key that was never stored cannot leak later.
- [ ] Generate the computer's device id once, randomly, and keep it. Why: it identifies the computer in the
  transcript the number covers.

**Sessions and sealing**

- [ ] Start a session as section 7 says, check the Kindle's MAC with `timingSafeEqual` before using the
  session, and start a new session after any `no-session`, `replay` or `bad-record`, after a restart, and
  when the counter would pass 2^32 - 1. Why: sessions are memory-only on both sides by design.
- [ ] Number requests from 1, never reuse a number in a session, even for a retry, and keep at most 32 in
  flight. Why: a repeated number would repeat a nonce, which breaks the cipher's guarantees.
- [ ] Seal every request and open every answer as section 8 says, with ChaCha20-Poly1305 through
  `crypto.webcrypto.subtle` (Electron's `createCipheriv` lacks it). Use no plaintext from a record that did
  not authenticate, and treat a body without its last record as failed. Why: a cut or altered body must
  never be shown or kept.
- [ ] Run `check-vectors.mjs` (or its functions) in Napture's tests, with the production functions. Why: it
  pins both sides to the same formulas.
- [ ] Send link requests from the main process with Node's `http` module, never from a renderer. Why: the
  keys stay in the main process, and the Kindle refuses browser-style requests.
- [ ] Treat plain errors as hints: never delete a pairing or warn of an attack because of one. Why: they are
  not authenticated.

**PDF push**

- [ ] Offer first, show that it is waiting for the Kindle (with Cancel) while the state is `asking`, send the
  body only after `accepted`, and say plainly when the Kindle declined or did not answer. Never offer the
  same PDF again by itself. Why: the Kindle imports nothing without its user's yes.

**Live view**

- [ ] Replace the hosted Live view page: open the sealed tiles and pen streams in the main process, decrypt
  there, and hand the frames to a renderer bundled with Napture that draws them (the frame format is in
  Grimoire's `rust/src/live.rs`). Why: the hosted page talked to the Kindle in plain HTTP, and the Kindle no
  longer serves it to the link.
- [ ] Load only Napture's own local content in the Live pane: block `will-navigate` and `will-redirect`,
  deny `setWindowOpenHandler`, attach no `webview`, keep `sandbox`, `contextIsolation` and a separate
  in-memory partition, and treat everything from the Kindle as data, never as HTML or script. Why: the pane
  shows content that comes from the network.

**IPC**

- [ ] In every link IPC handler, check `event.senderFrame` (the main frame of Napture's own link page, by its
  URL and origin) and refuse any other sender; check every argument's type and size; never return a key or a
  session secret to a renderer. Why: any frame that can reach IPC could otherwise drive the link.

**Removals**

- [ ] Remove every screen mirror and screenshot call, its IPC handler and its preload entry. Why: the
  protocol has no such route; the screen reaches a computer only through Live view, which shows its chip on
  the Kindle and keeps private screens private.
- [ ] Remove the code that listened for UDP change events; use `/link/v1/events`. Why: the Kindle no longer
  broadcasts changes.

**Forgetting**

- [ ] On Forget in Napture: send `/link/v1/unpair` in a session, then delete the pairing; if the Kindle cannot
  be reached, delete it anyway and tell the user to forget the computer on the Kindle too. Why: a pairing
  should end on both sides.
- [ ] On `unknown-peer`: say the Kindle does not recognise this computer, offer to pair again, and keep the
  stored pairing until the user decides. Why: the error is not authenticated.
