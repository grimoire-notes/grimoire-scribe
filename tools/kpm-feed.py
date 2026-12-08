#!/usr/bin/env python3
"""Update the KPM channels without downgrading either one.

A prerelease goes to preview only. A stable release goes to stable and is mirrored into preview,
so a preview subscriber is offered it too, unless preview already holds a newer version.

With --signature SIG (the maintainer's detached signature of SOURCE, made on the Mac with
tools/sign-release.sh), each channel written also gets release.json, SOURCE's exact bytes, and
release.json.sig, SIG: the signed release Grimoire checks before it offers an update (issue #426,
docs/RELEASING.md, Signing). SIG must be a listed maintainer key's signature of SOURCE
(tools/release_sig.py), or nothing is written."""
import argparse
import copy
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import release_sig  # noqa: E402


def channel_manifest(incoming, channel):
    """The repository manifest as CHANNEL publishes it: that channel's id, name and description
    (as tools/kpm-package.py writes them), with the same package and artifacts."""
    manifest = copy.deepcopy(incoming)
    manifest['id'] = 'grimoire' + channel
    manifest['name'] = 'Grimoire ' + channel
    manifest['description'] = 'Grimoire official ' + channel + ' channel'
    return manifest


def plan(target, data, artifact, signed=None):
    """What writing DATA (holding ARTIFACT) into the channel folder TARGET does: 'updated',
    'unchanged' or 'kept newer'. The same version with other bytes or metadata is refused. SIGNED,
    when given, is (release.json's bytes, release.json.sig's): a channel without those exact files
    is not unchanged."""
    current = target / 'manifest.json'
    if not current.exists():
        return 'updated'
    packages = json.loads(current.read_text()).get('packages') or {}
    artifacts = (packages.get('grimoire') or {}).get('artifacts') or []
    if not artifacts:
        # An emptied channel (the feeds' reset before 2.0.0-beta.0 left stable with no package) holds no
        # version to keep: 2.0.0's publication stopped here with a KeyError, and its feed went up by hand.
        return 'updated'
    old = artifacts[0]
    if old['version'] > artifact['version']:
        return 'kept newer'
    if old['version'] == artifact['version']:
        if old != artifact:
            raise ValueError('An existing version cannot be replaced with different package bytes or metadata')
        same = all((target / name).exists() and (target / name).read_text() == data
                   for name in ('manifest.json', 'manifest.v2.json'))
        if same and signed is not None:
            same = all((target / name).exists() and (target / name).read_bytes() == content
                       for name, content in zip(('release.json', 'release.json.sig'), signed))
        if same:
            return 'unchanged'
    return 'updated'


def update(source, destination, signature=None, keys=release_sig.KEYS):
    """Write SOURCE (a channel manifest from tools/kpm-package.py) into the feed folder
    DESTINATION, with SIGNATURE (a path: SOURCE's detached signature) as each channel's signed
    release. Returns {channel: 'updated' | 'unchanged' | 'kept newer'}."""
    signed = None
    if signature is not None:
        raw, sig = source.read_bytes(), signature.read_bytes()
        if release_sig.signer(raw, sig, release_sig.read_keys(keys)) is None:
            raise ValueError('The signature is not a listed maintainer key\'s signature of ' + str(source))
        signed = (raw, sig)
    incoming = json.loads(source.read_text())
    artifact = incoming['packages']['grimoire']['artifacts'][0]
    version = artifact['grimoire_version']
    channel = 'preview' if '-' in version else 'stable'
    if incoming['id'] != 'grimoire' + channel or incoming['manifest_version'] != 2:
        raise ValueError('Invalid Grimoire channel manifest')
    manifests = {channel: incoming}
    if channel == 'stable':
        manifests['preview'] = channel_manifest(incoming, 'preview')
    data = {name: json.dumps(manifest, ensure_ascii=False, indent=2) + '\n' for name, manifest in manifests.items()}
    # Every channel is checked before any is written: a refusal leaves both as they were.
    results = {name: plan(destination / name, data[name], artifact, signed) for name in manifests}
    for name, result in results.items():
        if result != 'updated':
            continue
        target = destination / name
        target.mkdir(parents=True, exist_ok=True)
        for filename in ('manifest.json', 'manifest.v2.json'):
            (target / filename).write_text(data[name])
        # (A channel's signed release is always the one its manifest offers, or none: an unsigned
        # publication by hand takes an earlier release's away.)
        for filename, content in zip(('release.json', 'release.json.sig'), signed or (None, None)):
            if content is not None:
                (target / filename).write_bytes(content)
            elif (target / filename).exists():
                (target / filename).unlink()
    return results


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('destination', type=Path)
    parser.add_argument('--signature', type=Path, help="SOURCE's detached signature (SOURCE.sig)")
    parser.add_argument('--keys', default=release_sig.KEYS, help=argparse.SUPPRESS)
    args = parser.parse_args()
    for name, result in update(args.source, args.destination, args.signature, args.keys).items():
        print(name + ': ' + result)
