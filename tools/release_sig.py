#!/usr/bin/env python3
"""Grimoire's release signatures, checked on the Mac and in CI (docs/RELEASING.md, Signing).

A signature is a detached Ed25519 signature: the 64 raw bytes of FILE.sig over the exact bytes of FILE, by one of
the maintainers' keys listed in rust/src/maintainer_keys.txt (the list Grimoire builds in, rust/src/sigs.rs).

  release_sig.py verify FILE SIG [--keys LIST]   exit 0 when SIG is a listed key's signature of FILE (and print
                                                 whose), 1 when it is not, 2 on a bad argument or list
  release_sig.py keys [--keys LIST]              print each listed key's fingerprint (the SHA-256 of its raw 32
                                                 bytes, in hex) and whose it is
  release_sig.py line PUBLIC.pem NAME            print the maintainer_keys.txt line of an Ed25519 public key in
                                                 PEM (what `openssl pkey -pubout` writes)

This file only verifies; the signatures are made with OpenSSL on the maintainer's Mac (tools/sign-release.sh),
and the private keys never come near it.
"""
import argparse
import base64
import hashlib
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ed25519_ref  # noqa: E402

KEYS = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'rust', 'src', 'maintainer_keys.txt')
SIG_LEN = 64
# An Ed25519 SubjectPublicKeyInfo is this 12-byte header and the raw 32-byte key (RFC 8410).
SPKI_PREFIX = bytes.fromhex('302a300506032b6570032100')


class ListError(ValueError):
    pass


def read_keys(path=KEYS):
    """The list's keys as [(raw 32 bytes, name)], in its order. Raises ListError on a malformed line, a point
    that is not an Ed25519 key, a key listed twice, or an empty list (as rust/src/sigs.rs keys_parse does)."""
    keys = []
    with open(path, encoding='utf-8') as f:
        for n, line in enumerate(f, 1):
            line = line.strip()
            if not line or line.startswith('#'):
                continue
            hexkey, _, name = line.partition(' ')
            if not re.fullmatch(r'[0-9a-f]{64}', hexkey) or not name.strip():
                raise ListError('%s:%d: not "<64 lower-case hex digits> <name>"' % (path, n))
            raw = bytes.fromhex(hexkey)
            if ed25519_ref._decompress(raw) is None:
                raise ListError('%s:%d: not an Ed25519 public key' % (path, n))
            if any(raw == k for k, _ in keys):
                raise ListError('%s:%d: the key is listed twice' % (path, n))
            keys.append((raw, name.strip()))
    if not keys:
        raise ListError('%s: no keys' % path)
    return keys


def fingerprint(raw):
    return hashlib.sha256(raw).hexdigest()


def signer(data, sig, keys):
    """The name of the listed key whose signature over data sig is, else None. A signature file is its 64 bytes,
    nothing more (a trailing newline makes it no signature)."""
    if len(sig) != SIG_LEN:
        return None
    for raw, name in keys:
        if ed25519_ref.verify(raw, data, sig):
            return name
    return None


def pem_public_key(text):
    """The raw 32-byte Ed25519 key of a PEM public key."""
    m = re.search(r'-----BEGIN PUBLIC KEY-----(.*?)-----END PUBLIC KEY-----', text, re.S)
    if not m:
        raise ValueError('no PEM public key')
    der = base64.b64decode(''.join(m.group(1).split()))
    if len(der) != len(SPKI_PREFIX) + 32 or not der.startswith(SPKI_PREFIX):
        raise ValueError('not an Ed25519 public key')
    return der[len(SPKI_PREFIX):]


def main(argv):
    p = argparse.ArgumentParser(description='Check Grimoire release signatures.')
    sub = p.add_subparsers(dest='cmd', required=True)
    v = sub.add_parser('verify')
    v.add_argument('file')
    v.add_argument('sig')
    v.add_argument('--keys', default=KEYS)
    k = sub.add_parser('keys')
    k.add_argument('--keys', default=KEYS)
    ln = sub.add_parser('line')
    ln.add_argument('pem')
    ln.add_argument('name')
    a = p.parse_args(argv)
    try:
        if a.cmd == 'line':
            with open(a.pem, encoding='ascii') as f:
                raw = pem_public_key(f.read())
            print('%s %s' % (raw.hex(), a.name))
            return 0
        keys = read_keys(a.keys)
        if a.cmd == 'keys':
            for raw, name in keys:
                print('%s  %s' % (fingerprint(raw), name))
            return 0
        with open(a.file, 'rb') as f:
            data = f.read()
        try:
            with open(a.sig, 'rb') as f:
                sig = f.read(SIG_LEN + 1)
        except FileNotFoundError:
            print('release_sig: %s: no signature' % a.sig, file=sys.stderr)
            return 1
    except (OSError, ValueError) as e:
        print('release_sig: %s' % e, file=sys.stderr)
        return 2
    name = signer(data, sig, keys)
    if name is None:
        print('release_sig: %s is not signed by a listed key (%s)' % (a.file, a.sig), file=sys.stderr)
        return 1
    print('%s: signed by %s' % (a.file, name))
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
