#!/usr/bin/env python3
# The channels' signed releases for a Settings > Updates scenario, in update-served/ of the data root, where
# tests/update-curl/curl answers from: each channel's release.json (a release's KPM manifest, as
# tools/kpm-package.py writes it) and release.json.sig, and the package a release names.
#   signed   preview offers 9.0.0-beta.9 and stable 1.2.0, both signed with the test key (tests/sign_fixture.py),
#            9.0.0-beta.9's package served with the bytes its release gives
#   refused  preview's 9.0.0-beta.9 is signed but its package is served with other bytes than its release gives;
#            stable's 1.2.0 is signed by a key Grimoire does not list
# Usage: update_feed.py signed|refused DATA_ROOT
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'tools'))
import ed25519_ref  # noqa: E402
import sign_fixture  # noqa: E402

RAW = 'raw.githubusercontent.com/grimoire-notes/grimoire-scribe/kpm'
RELEASES = 'github.com/grimoire-notes/grimoire-scribe/releases/download'
# A key no build lists (its seed from a sentence, like the test key's).
STRANGER = hashlib.sha256(b'grimoire-scribe tests: a key no build lists').digest()


def kpm_number(version):
    core, _, pre = version.partition('-')
    major, minor, patch = map(int, core.split('.'))
    stage = 9999 if not pre else (1000 if pre.startswith('beta.') else 5000) + int(pre.split('.')[1])
    return [major, minor, patch * 10000 + stage]


def release(version, package):
    n = kpm_number(version)
    name = 'grimoire_%d.%d.%d_kindlehf.kpkg' % tuple(n)
    channel = 'preview' if '-' in version else 'stable'
    desc = 'Handwriting notebooks for the jailbroken Kindle Scribe. ' + version
    manifest = {
        'manifest_version': 2, 'id': 'grimoire' + channel, 'name': 'Grimoire ' + channel,
        'description': 'Grimoire official ' + channel + ' channel',
        'packages': {'grimoire': {'name': 'Grimoire', 'author': 'Ganten', 'description': desc, 'artifacts': [{
            'url': 'https://%s/v%s/%s' % (RELEASES, version, name), 'version': n, 'dependencies': [],
            'supported_platforms': ['kindlehf'], 'grimoire_version': version,
            'sha256': hashlib.sha256(package).hexdigest()}]}},
    }
    return name, (json.dumps(manifest, ensure_ascii=False, indent=2) + '\n').encode()


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'wb') as f:
        f.write(data)


def main(kind, root):
    served = os.path.join(root, 'update-served')
    for channel, version in (('preview', '9.0.0-beta.9'), ('stable', '1.2.0')):
        package = ('stands in for Grimoire %s (tests/update_feed.py)\n' % version).encode()
        name, data = release(version, package)
        write(os.path.join(served, RAW, channel, 'release.json'), data)
        stranger = kind == 'refused' and channel == 'stable'
        sig = ed25519_ref.sign(STRANGER, data) if stranger else sign_fixture.sign(data)
        write(os.path.join(served, RAW, channel, 'release.json.sig'), sig)
        if kind == 'refused' and channel == 'preview':
            package = b'other bytes than the signed release gives\n'
        write(os.path.join(served, RELEASES, 'v' + version, name), package)


if __name__ == '__main__':
    if len(sys.argv) != 3 or sys.argv[1] not in ('signed', 'refused'):
        sys.exit('usage: update_feed.py signed|refused DATA_ROOT')
    main(sys.argv[1], sys.argv[2])
