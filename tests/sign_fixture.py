#!/usr/bin/env python3
"""Signs test fixtures with Grimoire's test key: sign_fixture.py FILE... writes FILE.sig beside each.

The test key's secret is the SHA-256 of a public sentence (TEST_SEED_TEXT, the same as rust/src/sigs.rs's), so
anyone can make it: it signs only fixtures. Only the test and simulator builds accept it (sigs.rs adds its public
key to the list under cfg(any(test, feature = "sim"))); a Kindle build never does. Real releases are signed with a
maintainer's own key on their Mac (tools/sign-release.sh).
"""
import hashlib
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'tools'))
import ed25519_ref  # noqa: E402

TEST_SEED_TEXT = b'grimoire-scribe test signing key: public on purpose, signs only test fixtures'
SEED = hashlib.sha256(TEST_SEED_TEXT).digest()


def public_key():
    return ed25519_ref.public_key(SEED)


def sign(data):
    return ed25519_ref.sign(SEED, data)


def sign_file(path):
    with open(path, 'rb') as f:
        sig = sign(f.read())
    with open(path + '.sig', 'wb') as f:
        f.write(sig)


if __name__ == '__main__':
    if len(sys.argv) < 2:
        sys.exit('usage: sign_fixture.py FILE...')
    for p in sys.argv[1:]:
        sign_file(p)
