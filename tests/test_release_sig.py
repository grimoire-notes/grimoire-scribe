#!/usr/bin/env python3
"""The release signatures' tools (issue #426, docs/RELEASING.md, Signing): tools/ed25519_ref.py against RFC 8032's
test vectors; tools/release_sig.py's key list, verify and PEM line; tools/sign-release.sh with a throwaway key
made here by OpenSSL (skipped without OpenSSL 3 or newer); tools/store-pins.py on the Store fixture; the test key
tests/sign_fixture.py signs with being the one rust/src/sigs.rs builds into the test and simulator builds."""
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.join(HERE, '..')
sys.path.insert(0, os.path.join(REPO, 'tools'))
sys.path.insert(0, HERE)
import ed25519_ref  # noqa: E402
import release_sig  # noqa: E402
import sign_fixture  # noqa: E402

# RFC 8032 section 7.1, TEST 1, TEST 2 and TEST 3: (secret, public, message, signature).
VECTORS = [
    ('9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60',
     'd75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a', '',
     'e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b'),
    ('4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb',
     '3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c', '72',
     '92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00'),
    ('c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7',
     'fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025', 'af82',
     '6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a'),
]


def openssl3():
    for c in (os.environ.get('OPENSSL'), shutil.which('openssl'), '/opt/homebrew/opt/openssl@3/bin/openssl',
              '/usr/local/opt/openssl@3/bin/openssl'):
        if c and os.path.exists(c):
            v = subprocess.run([c, 'version'], capture_output=True, text=True).stdout
            if re.match(r'OpenSSL ([3-9]|[1-9][0-9])', v):
                return c
    return None


class Signatures(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix='sig-')
        self.addCleanup(shutil.rmtree, self.tmp)

    def path(self, name, data=None):
        p = os.path.join(self.tmp, name)
        if data is not None:
            with open(p, 'wb') as f:
                f.write(data)
        return p

    def test_the_reference_holds_to_rfc_8032(self):
        for secret, public, msg, sig in VECTORS:
            s, m = bytes.fromhex(secret), bytes.fromhex(msg)
            self.assertEqual(ed25519_ref.public_key(s).hex(), public)
            self.assertEqual(ed25519_ref.sign(s, m).hex(), sig)
            self.assertTrue(ed25519_ref.verify(bytes.fromhex(public), m, bytes.fromhex(sig)))
            bad = bytearray(bytes.fromhex(sig))
            bad[5] ^= 1
            self.assertFalse(ed25519_ref.verify(bytes.fromhex(public), m, bytes(bad)))
            self.assertFalse(ed25519_ref.verify(bytes.fromhex(public), m + b'x', bytes.fromhex(sig)))

    def test_the_test_key_is_the_one_the_test_builds_list(self):
        with open(os.path.join(REPO, 'rust', 'src', 'sigs.rs'), encoding='utf-8') as f:
            sigs_rs = f.read()
        self.assertIn(sign_fixture.TEST_SEED_TEXT.decode(), sigs_rs)
        listed = re.search(r'pub const TEST_KEY: MaintainerKey = MaintainerKey \{\s*key: \[(.*?)\]', sigs_rs, re.S).group(1)
        self.assertEqual(bytes(int(b, 16) for b in re.findall(r'0x([0-9a-f]{2})', listed)), sign_fixture.public_key())
        # ...and never a maintainer key: a Kindle build does not accept it.
        self.assertNotIn(sign_fixture.public_key(), [k for k, _ in release_sig.read_keys()])

    def test_the_key_list_reads_and_a_bad_one_is_refused(self):
        keys = release_sig.read_keys()
        self.assertEqual(release_sig.fingerprint(keys[0][0]), 'be4f72a5db42fc298da5cb16bf9566ee66fb5a969b89c9f1678e21468282fb75')
        pub = sign_fixture.public_key().hex()
        for text in ('', '# only a comment\n', pub.upper() + ' x\n', pub + '\n', pub + ' a\n' + pub + ' b\n', 'ff' * 31 + '7f x\n'):
            with self.assertRaises(release_sig.ListError, msg=text):
                release_sig.read_keys(self.path('keys.txt', text.encode()))

    def test_verify_takes_any_listed_key_and_nothing_else(self):
        other_seed = hashlib.sha256(b'a second maintainer, for the test').digest()
        keys = self.path('keys.txt', ('%s first\n%s second\n' % (sign_fixture.public_key().hex(), ed25519_ref.public_key(other_seed).hex())).encode())
        data = self.path('release.json', b'{"a": 1}\n')

        def verify(sig):
            if sig is not None:
                self.path('release.json.sig', sig)
            elif os.path.exists(self.path('release.json.sig')):
                os.remove(self.path('release.json.sig'))
            return subprocess.run([sys.executable, '-I', os.path.join(REPO, 'tools', 'release_sig.py'), 'verify', data,
                                   self.path('release.json.sig'), '--keys', keys], capture_output=True, text=True)
        good = sign_fixture.sign(b'{"a": 1}\n')
        p = verify(good)
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn('signed by first', p.stdout)
        self.assertEqual(verify(ed25519_ref.sign(other_seed, b'{"a": 1}\n')).returncode, 0, 'the second listed key')
        stranger = hashlib.sha256(b'nobody listed').digest()
        self.assertEqual(verify(ed25519_ref.sign(stranger, b'{"a": 1}\n')).returncode, 1, 'a key not listed')
        self.assertEqual(verify(sign_fixture.sign(b'{"a": 2}\n')).returncode, 1, 'other bytes')
        self.assertEqual(verify(good + b'\n').returncode, 1, 'a trailing newline')
        self.assertEqual(verify(good[:63]).returncode, 1, 'cut short')
        self.assertEqual(verify(None).returncode, 1, 'missing')
        # The built-in list (the owner's key alone) does not take the test key.
        p = subprocess.run([sys.executable, '-I', os.path.join(REPO, 'tools', 'release_sig.py'), 'verify', data,
                            self.path('release.json.sig', good)], capture_output=True, text=True)
        self.assertEqual(p.returncode, 1)

    def test_sign_release_signs_with_a_key_on_the_list_only(self):
        ssl = openssl3()
        if not ssl:
            self.skipTest('no OpenSSL 3 or newer')
        key = self.path('throwaway.key')
        subprocess.run([ssl, 'genpkey', '-algorithm', 'ed25519', '-out', key], check=True, capture_output=True)
        os.chmod(key, 0o600)
        pem = self.path('throwaway.pub')
        subprocess.run([ssl, 'pkey', '-in', key, '-pubout', '-out', pem], check=True, capture_output=True)
        line = subprocess.run([sys.executable, '-I', os.path.join(REPO, 'tools', 'release_sig.py'), 'line', pem, 'throwaway'],
                              capture_output=True, text=True, check=True).stdout
        self.assertRegex(line, r'^[0-9a-f]{64} throwaway\n$')
        keys = self.path('keys.txt', line.encode())
        data = self.path('index.json', b'{"version": 1, "packages": []}\n')
        env = dict(os.environ, OPENSSL=ssl, KEYS=keys)
        p = subprocess.run(['sh', os.path.join(REPO, 'tools', 'sign-release.sh'), key, data], env=env, capture_output=True, text=True)
        self.assertEqual(p.returncode, 0, p.stderr)
        with open(data + '.sig', 'rb') as f:
            sig = f.read()
        self.assertEqual(len(sig), 64)
        self.assertTrue(ed25519_ref.verify(bytes.fromhex(line.split()[0]), b'{"version": 1, "packages": []}\n', sig))
        self.assertNotIn('PRIVATE', p.stdout + p.stderr)  # the key is never printed
        # A key whose line is not on the list signs nothing usable: no .sig is left.
        env['KEYS'] = self.path('other.txt', (sign_fixture.public_key().hex() + ' tests\n').encode())
        p = subprocess.run(['sh', os.path.join(REPO, 'tools', 'sign-release.sh'), key, data], env=env, capture_output=True, text=True)
        self.assertEqual(p.returncode, 1)
        self.assertFalse(os.path.exists(data + '.sig'))
        # A loose key is warned about.
        os.chmod(key, 0o644)
        env['KEYS'] = keys
        p = subprocess.run(['sh', os.path.join(REPO, 'tools', 'sign-release.sh'), key, data], env=env, capture_output=True, text=True)
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn('should be 600', p.stderr)

    def test_the_store_fixtures_are_pinned_and_signed_by_the_test_key(self):
        keys = self.path('keys.txt', (sign_fixture.public_key().hex() + ' tests\n').encode())
        d = os.path.join(REPO, 'tests', 'fixtures', 'package-store', 'package-store')
        p = subprocess.run([sys.executable, '-I', os.path.join(REPO, 'tools', 'store-pins.py'), os.path.join(d, 'index.json'),
                            '--root', os.path.join(d, 'assets'), '--check'], capture_output=True, text=True)
        self.assertEqual(p.returncode, 0, p.stderr)
        for d in (d, os.path.join(REPO, 'tests', 'fixtures', 'package-updates', 'package-store')):
            with open(os.path.join(d, 'index.json'), 'rb') as f, open(os.path.join(d, 'index.json.sig'), 'rb') as g:
                self.assertEqual(release_sig.signer(f.read(), g.read(), release_sig.read_keys(keys)), 'tests',
                                 d + ': re-sign it with tests/sign_fixture.py')

    def test_store_pins_fills_and_checks_the_pins(self):
        d = os.path.join(self.tmp, 'store')
        shutil.copytree(os.path.join(REPO, 'tests', 'fixtures', 'package-store', 'package-store', 'assets'), d)
        index = os.path.join(d, 'index.json')
        with open(index, 'w') as f:
            f.write('{"version": 1, "packages": [{"id": "com.example.timer", "version": "1.0.0", '
                    '"manifest": "packages/com.example.timer/package.yaml"}]}\n')
        tool = [sys.executable, '-I', os.path.join(REPO, 'tools', 'store-pins.py'), index]
        self.assertEqual(subprocess.run(tool + ['--check'], capture_output=True).returncode, 1, 'no pins yet')
        self.assertEqual(subprocess.run(tool, capture_output=True).returncode, 0)
        import json
        with open(index) as f:
            e = json.load(f)['packages'][0]
        self.assertEqual(e['capabilities'], ['editor:overlay', 'storage:widget-local'])
        self.assertRegex(e['sha256'], r'^[0-9a-f]{64}$')
        self.assertEqual(subprocess.run(tool + ['--check'], capture_output=True).returncode, 0)
        # An artifact whose bytes are not its manifest's is refused, and nothing is written.
        art = os.path.join(d, 'packages', 'com.example.timer', 'timer.bin')
        if os.path.exists(art):
            with open(art, 'ab') as f:
                f.write(b'changed')
            self.assertEqual(subprocess.run(tool, capture_output=True).returncode, 1)


if __name__ == '__main__':
    unittest.main()
