// Reproduces docs/link-protocol/vectors.json with Node's built-in crypto only (LINK-PROTOCOL.md).
//
//   node docs/link-protocol/check-vectors.mjs [vectors.json]
//   ELECTRON_RUN_AS_NODE=1 <electron binary> docs/link-protocol/check-vectors.mjs [vectors.json]
//
// It doubles as a reference for a computer's side of the protocol: each function below is one formula of the
// spec, named as the spec names it. ChaCha20-Poly1305 goes through crypto.webcrypto.subtle because Electron's
// crypto (BoringSSL) has no 'chacha20-poly1305' for createCipheriv; where createCipheriv has it (plain Node),
// the script seals every record both ways and checks that the two agree.

import crypto from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const subtle = crypto.webcrypto.subtle;
const enc = new TextEncoder();
const VERSION = 1;
const DIR_C2K = 1;
const DIR_K2C = 2;
const RECORD_MAX = 65536;
const TAG = 16;
const L = (s) => Buffer.from(`grimoire-link/1 ${s}`, 'latin1');

// ---- primitives (built-ins only) ----

const sha256 = (...parts) => {
  const h = crypto.createHash('sha256');
  for (const p of parts) h.update(p);
  return h.digest();
};
const hmac = (key, ...parts) => {
  const m = crypto.createHmac('sha256', key);
  for (const p of parts) m.update(p);
  return m.digest();
};
// HKDF-SHA256 (RFC 5869): hkdfSync is Extract then Expand.
const hkdf = (ikm, salt, info, len) => Buffer.from(crypto.hkdfSync('sha256', ikm, salt, info, len));

// An X25519 private key from 32 raw bytes (PKCS#8 DER), and a public one from 32 raw bytes (JWK). A computer
// that makes its keys with generateKeyPairSync('x25519') reads the raw public key from export({format:'jwk'}).x.
const PKCS8_X25519 = Buffer.from('302e020100300506032b656e04220420', 'hex');
const privateFromRaw = (raw) => crypto.createPrivateKey({ key: Buffer.concat([PKCS8_X25519, raw]), format: 'der', type: 'pkcs8' });
const publicFromRaw = (raw) => crypto.createPublicKey({ key: { kty: 'OKP', crv: 'X25519', x: raw.toString('base64url') }, format: 'jwk' });
const rawPublic = (key) => Buffer.from(crypto.createPublicKey(key).export({ format: 'jwk' }).x, 'base64url');
// X25519, refusing the all-zero result: OpenSSL and BoringSSL throw for it; the explicit check covers any build
// that would not.
const x25519 = (privateKey, publicRaw) => {
  let shared;
  try {
    shared = crypto.diffieHellman({ privateKey, publicKey: publicFromRaw(publicRaw) });
  } catch (e) {
    return null;
  }
  return shared.equals(Buffer.alloc(32)) ? null : shared;
};
// Comparison of MACs, commitments and tags: timingSafeEqual needs equal lengths, so lengths are compared first
// (they are public).
const same = (a, b) => a.length === b.length && crypto.timingSafeEqual(a, b);

// ChaCha20-Poly1305 through WebCrypto (works in Electron): ciphertext || 16-byte tag.
const aeadKeys = new Map();
const aeadKey = async (key) => {
  const k = key.toString('hex');
  if (!aeadKeys.has(k)) aeadKeys.set(k, await subtle.importKey('raw-secret', key, { name: 'ChaCha20-Poly1305' }, false, ['encrypt', 'decrypt']));
  return aeadKeys.get(k);
};
const aeadSeal = async (key, nonce, aad, plain) =>
  Buffer.from(await subtle.encrypt({ name: 'ChaCha20-Poly1305', iv: nonce, additionalData: aad, tagLength: 128 }, await aeadKey(key), plain));
const aeadOpen = async (key, nonce, aad, sealed) => {
  try {
    return Buffer.from(await subtle.decrypt({ name: 'ChaCha20-Poly1305', iv: nonce, additionalData: aad, tagLength: 128 }, await aeadKey(key), sealed));
  } catch (e) {
    return null;
  }
};
// The same through createCipheriv, where the build has it (plain Node with OpenSSL), to cross-check WebCrypto.
const hasCipheriv = crypto.getCiphers().includes('chacha20-poly1305');
const aeadSealCipheriv = (key, nonce, aad, plain) => {
  const c = crypto.createCipheriv('chacha20-poly1305', key, nonce, { authTagLength: TAG });
  c.setAAD(aad, { plaintextLength: plain.length });
  return Buffer.concat([c.update(plain), c.final(), c.getAuthTag()]);
};

// ---- the protocol's formulas ----

// lp(x) = u16be(len(x)) || x
const lp = (x) => {
  if (x.length > 0xffff) throw new Error('field too long');
  const n = Buffer.alloc(2);
  n.writeUInt16BE(x.length);
  return Buffer.concat([n, x]);
};

// commit = SHA-256(L_COMMIT || pk_C || N_C)
const commitOf = (pkC, nC) => sha256(L('commit'), pkC, nC);

// T = lp(L_PAIR) || lp(u8 v) || lp(id_K) || lp(name_K) || lp(id_C) || lp(name_C) || lp(pk_K) || lp(pk_C) || lp(N_K) || lp(N_C)
const pairTranscript = (f) =>
  Buffer.concat([L('pair'), Buffer.from([VERSION]), f.idK, f.nameK, f.idC, f.nameC, f.pkK, f.pkC, f.nK, f.nC].map(lp));

// number = u64be(SHA-256(L_NUMBER || th)[0..8]) mod 1 000 000, shown as six digits
const numberOf = (th) => (sha256(L('number'), th).readBigUInt64BE(0) % 1000000n).toString().padStart(6, '0');

const pairKeys = (dh, th) => {
  const confirmKey = hkdf(dh, th, L('pair confirm key'), 32);
  return {
    confirmKey,
    linkKey: hkdf(dh, th, L('link key'), 32),
    peerId: hkdf(dh, th, L('peer id'), 16),
    macC: hmac(confirmKey, L('computer confirms'), th),
    macK: hmac(confirmKey, L('kindle confirms'), th),
  };
};

// Ts = lp(L_SESSION) || lp(u8 v) || lp(peer_id) || lp(nc) || lp(ns) || lp(E_C) || lp(E_K)
const sessionTranscript = (peerId, nc, ns, eC, eK) => Buffer.concat([L('session'), Buffer.from([VERSION]), peerId, nc, ns, eC, eK].map(lp));

// IKM_s = LTK || X25519(e, E_other): the link key authenticates; the ephemeral exchange means a link key read
// later does not open this session.
const sessionIkm = (linkKey, dhE) => Buffer.concat([linkKey, dhE]);

const sessionKeys = (ikm, ths) => {
  const confirmKey = hkdf(ikm, ths, L('session confirm key'), 32);
  return {
    sid: hkdf(ikm, ths, L('session id'), 16),
    c2k: hkdf(ikm, ths, L('computer to kindle'), 32),
    k2c: hkdf(ikm, ths, L('kindle to computer'), 32),
    confirmKey,
    macK: hmac(confirmKey, L('kindle session'), ths),
    macC: hmac(confirmKey, L('computer session'), ths),
  };
};

// nonce = u8(dir) || u8(last) || 0x00 0x00 || u32be(n) || u32be(i)
const nonceOf = (dir, last, n, i) => {
  const b = Buffer.alloc(12);
  b[0] = dir;
  b[1] = last ? 1 : 0;
  b.writeUInt32BE(n, 4);
  b.writeUInt32BE(i, 8);
  return b;
};

// aad = lp(L_RECORD) || lp(route)
const aadOf = (route) => Buffer.concat([lp(L('record')), lp(Buffer.from(route, 'latin1'))]);

// record = u32be(len(c)) || c, c = ChaCha20-Poly1305(key, nonce, aad, plaintext) with its tag
const sealRecord = async (key, dir, n, i, last, route, plain) => {
  if (plain.length > RECORD_MAX) throw new Error('record too long');
  const c = await aeadSeal(key, nonceOf(dir, last, n, i), aadOf(route), plain);
  if (hasCipheriv && !same(c, aeadSealCipheriv(key, nonceOf(dir, last, n, i), aadOf(route), plain))) throw new Error('WebCrypto and createCipheriv disagree');
  const len = Buffer.alloc(4);
  len.writeUInt32BE(c.length);
  return Buffer.concat([len, c]);
};

const sealBody = async (key, dir, n, route, plains) => {
  const out = [];
  for (let i = 0; i < plains.length; i++) out.push(await sealRecord(key, dir, n, i, i === plains.length - 1, route, plains[i]));
  return Buffer.concat(out);
};

// Opens a body record by record; a record is used only after it authenticates. The last-record flag is in the
// nonce, so a record is tried as not-last, then as last; a body that ends without a last record is truncated.
const openBody = async (key, dir, n, route, body) => {
  const aad = aadOf(route);
  const out = [];
  let at = 0;
  for (let i = 0; ; i++) {
    if (body.length - at < 4) return { error: 'truncated' };
    const len = body.readUInt32BE(at);
    if (len < TAG || len > RECORD_MAX + TAG) return { error: 'length' };
    if (body.length - at - 4 < len) return { error: 'truncated' };
    const sealed = body.subarray(at + 4, at + 4 + len);
    const end = at + 4 + len;
    let p = await aeadOpen(key, nonceOf(dir, false, n, i), aad, sealed);
    if (p) {
      out.push(p);
      at = end;
      continue;
    }
    p = await aeadOpen(key, nonceOf(dir, true, n, i), aad, sealed);
    if (p) {
      out.push(p);
      return end === body.length ? { plains: out } : { error: 'trailing' };
    }
    return { error: 'tag' };
  }
};

// K_find = HKDF(LTK, peer_id, L_FIND_KEY, 32); probe and answer datagrams
const findKey = (linkKey, peerId) => hkdf(linkKey, peerId, L('find key'), 32);
const findProbe = (kf, r) => {
  const tag = hmac(kf, L('find'), r).subarray(0, 16);
  return { tag, datagram: `GRIMOIRE-LINK-FIND/1 ${r.toString('hex')} ${tag.toString('hex')}` };
};
const findAnswer = (kf, r, port) => {
  const p = Buffer.alloc(2);
  p.writeUInt16BE(port);
  const tag = hmac(kf, L('here'), r, p).subarray(0, 16);
  return { tag, datagram: `GRIMOIRE-LINK-HERE/1 ${port} ${tag.toString('hex')}` };
};

// ---- the check ----

const HEX = /^(?:[0-9a-f]{2})*$/;
const h = (s) => {
  if (typeof s !== 'string' || !HEX.test(s)) throw new Error(`not lowercase hex: ${s}`);
  return Buffer.from(s, 'hex');
};
let passed = 0;
let failed = 0;
const eq = (what, got, want) => {
  const g = Buffer.isBuffer(got) ? got.toString('hex') : String(got);
  if (g === want) passed++;
  else {
    failed++;
    console.error(`MISMATCH ${what}\n  got  ${g}\n  want ${want}`);
  }
};
const ok = (what, cond) => {
  if (cond) passed++;
  else {
    failed++;
    console.error(`FAILED ${what}`);
  }
};

const path = process.argv[2] || join(dirname(fileURLToPath(import.meta.url)), 'vectors.json');
const v = JSON.parse(readFileSync(path, 'utf8'));

// The RFC anchors.
const p = v.primitives;
{
  const x = p.x25519_rfc7748_6_1;
  const a = privateFromRaw(h(x.alice_secret));
  const b = privateFromRaw(h(x.bob_secret));
  eq('rfc7748 alice public', rawPublic(a), x.alice_public);
  eq('rfc7748 bob public', rawPublic(b), x.bob_public);
  eq('rfc7748 shared', x25519(a, h(x.bob_public)), x.shared);
  const lo = p.x25519_low_order;
  for (const pub of lo.publics_refused) ok(`low-order public ${pub} refused`, x25519(privateFromRaw(h(lo.secret)), h(pub)) === null);
  const m = p.hmac_sha256_rfc4231_2;
  eq('rfc4231 hmac', hmac(Buffer.from(m.key_text), Buffer.from(m.data_text)), m.mac);
  const k = p.hkdf_sha256_rfc5869_a1;
  eq('rfc5869 hkdf', hkdf(h(k.ikm), h(k.salt), h(k.info), k.length), k.okm);
  const c = p.chacha20poly1305_rfc8439_2_8_2;
  const sealed = await aeadSeal(h(c.key), h(c.nonce), h(c.aad), Buffer.from(c.plaintext_text));
  eq('rfc8439 ciphertext', sealed.subarray(0, sealed.length - TAG), c.ciphertext);
  eq('rfc8439 tag', sealed.subarray(sealed.length - TAG), c.tag);
}

// Pairing.
const pr = v.pairing;
const i = pr.inputs;
const d = pr.derived;
ok('pairing version', i.version === VERSION);
const skK = privateFromRaw(h(i.kindle_secret));
const skC = privateFromRaw(h(i.computer_secret));
const pkK = rawPublic(skK);
const pkC = rawPublic(skC);
eq('kindle public', pkK, d.kindle_public);
eq('computer public', pkC, d.computer_public);
const nK = h(i.kindle_random);
const nC = h(i.computer_random);
const commit = commitOf(pkC, nC);
eq('commit', commit, d.commit);
const t = pairTranscript({
  idK: h(i.kindle_id),
  nameK: Buffer.from(i.kindle_name, 'utf8'),
  idC: h(i.computer_id),
  nameC: Buffer.from(i.computer_name, 'utf8'),
  pkK,
  pkC,
  nK,
  nC,
});
eq('pair transcript', t, d.transcript);
const th = sha256(t);
eq('pair transcript hash', th, d.transcript_hash);
eq('number', numberOf(th), d.number);
const dhK = x25519(skK, pkC);
const dhC = x25519(skC, pkK);
ok("both sides' shared secrets agree", dhK && dhC && same(dhK, dhC));
eq('shared', dhK, d.shared);
const keys = pairKeys(dhC, th);
eq('pair confirm key', keys.confirmKey, d.confirm_key);
eq('link key', keys.linkKey, d.link_key);
eq('peer id', keys.peerId, d.peer_id);
eq('computer confirm mac', keys.macC, d.computer_confirm_mac);
eq('kindle confirm mac', keys.macK, d.kindle_confirm_mac);
const m = pr.messages;
eq('begin_request id', m.begin_request.id, i.computer_id);
eq('begin_request name', m.begin_request.name, i.computer_name);
eq('begin_request pub', m.begin_request.pub, pkC.toString('hex'));
eq('begin_request commit', m.begin_request.commit, commit.toString('hex'));
eq('begin_response ps', m.begin_response.ps, i.pairing_session);
eq('begin_response pub', m.begin_response.pub, pkK.toString('hex'));
eq('begin_response random', m.begin_response.random, nK.toString('hex'));
eq('reveal_request random', m.reveal_request.random, nC.toString('hex'));
eq('confirm_request mac', m.confirm_request.mac, keys.macC.toString('hex'));
eq('status_response_done mac', m.status_response_done.mac, keys.macK.toString('hex'));
// The Kindle's side of the reveal: the commitment is checked before anything is derived.
ok('the reveal matches the commitment', same(commitOf(h(m.begin_request.pub), h(m.reveal_request.random)), h(m.begin_request.commit)));
ok('a wrong reveal fails the commitment', !same(commitOf(pkC, nK), commit));
// The computer's side of the last step: the Kindle's MAC is checked before the pairing is kept.
ok("the Kindle's confirm MAC checks", same(h(m.status_response_done.mac), hmac(keys.confirmKey, L('kindle confirms'), th)));

// Session.
const se = v.session;
const si = se.inputs;
const sd = se.derived;
eq('session link key is the pairing\'s', h(si.link_key), d.link_key);
eq('session peer id is the pairing\'s', h(si.peer_id), d.peer_id);
const ecS = privateFromRaw(h(si.computer_ephemeral_secret));
const ekS = privateFromRaw(h(si.kindle_ephemeral_secret));
const eC = rawPublic(ecS);
const eK = rawPublic(ekS);
eq('computer ephemeral public', eC, sd.computer_ephemeral_public);
eq('kindle ephemeral public', eK, sd.kindle_ephemeral_public);
const ts = sessionTranscript(h(si.peer_id), h(si.computer_random), h(si.kindle_random), eC, eK);
eq('session transcript', ts, sd.transcript);
const ths = sha256(ts);
eq('session transcript hash', ths, sd.transcript_hash);
const dhE = x25519(ecS, eK);
ok("both sides' ephemeral secrets agree", dhE && same(dhE, x25519(ekS, eC)));
eq('ephemeral shared', dhE, sd.ephemeral_shared);
const ikm = sessionIkm(h(si.link_key), dhE);
eq('session ikm', ikm, sd.session_ikm);
const s = sessionKeys(ikm, ths);
eq('session id', s.sid, sd.session_id);
eq('computer to kindle key', s.c2k, sd.computer_to_kindle);
eq('kindle to computer key', s.k2c, sd.kindle_to_computer);
eq('session confirm key', s.confirmKey, sd.confirm_key);
eq('kindle session mac', s.macK, sd.kindle_mac);
eq('computer session mac', s.macC, sd.computer_mac);
const sm = se.messages;
eq('start_request pub', sm.start_request.pub, eC.toString('hex'));
eq('start_response pub', sm.start_response.pub, eK.toString('hex'));
eq('start_response sid', sm.start_response.sid, s.sid.toString('hex'));
// The computer's side: the Kindle's MAC is checked (constant time) before the session is used.
ok("the Kindle's session MAC checks", same(h(sm.start_response.mac), hmac(s.confirmKey, L('kindle session'), ths)));
eq('start_response mac', sm.start_response.mac, s.macK.toString('hex'));
eq('confirm_request mac', sm.confirm_request.mac, s.macC.toString('hex'));

// Bodies.
for (const b of v.bodies) {
  const key = b.key === 'computer_to_kindle' ? s.c2k : s.k2c;
  const got = await openBody(key, b.direction, b.counter, b.route, h(b.body));
  if (b.expect === 'ok') {
    ok(`${b.name}: opens`, !got.error);
    if (got.error) continue;
    eq(`${b.name}: aad`, aadOf(b.route), b.aad);
    ok(`${b.name}: record count`, got.plains.length === b.records.length);
    const resealed = [];
    for (const [ri, r] of b.records.entries()) {
      ok(`${b.name}: record ${ri} last flag`, r.last === (ri === b.records.length - 1));
      eq(`${b.name}: record ${ri} plaintext`, got.plains[ri], r.plaintext);
      eq(`${b.name}: record ${ri} nonce`, nonceOf(b.direction, r.last, b.counter, ri), r.nonce);
      const rec = await sealRecord(key, b.direction, b.counter, ri, r.last, b.route, h(r.plaintext));
      eq(`${b.name}: record ${ri} sealed`, rec, r.record);
      resealed.push(rec);
    }
    eq(`${b.name}: body`, Buffer.concat(resealed), b.body);
    eq(`${b.name}: sealBody`, await sealBody(key, b.direction, b.counter, b.route, b.records.map((r) => h(r.plaintext))), b.body);
  } else {
    eq(`${b.name}: refused as`, got.error || 'ok', b.expect);
  }
}

// Find.
{
  const f = v.find;
  const kf = findKey(h(f.inputs.link_key), h(f.inputs.peer_id));
  eq('find key', kf, f.derived.find_key);
  const r = h(f.inputs.random);
  const pp = findProbe(kf, r);
  eq('probe tag', pp.tag, f.derived.probe_tag);
  eq('probe', pp.datagram, f.derived.probe);
  const aa = findAnswer(kf, r, f.inputs.port);
  eq('answer tag', aa.tag, f.derived.answer_tag);
  eq('answer', aa.datagram, f.derived.answer);
}

const where = process.versions.electron ? `Electron ${process.versions.electron}, Node ${process.versions.node}` : `Node ${process.versions.node}`;
console.log(`check-vectors (${where}; AEAD by WebCrypto${hasCipheriv ? ', cross-checked with createCipheriv' : ''}): ${passed} values agree, ${failed} differ (${path})`);
process.exit(failed === 0 ? 0 : 1);
