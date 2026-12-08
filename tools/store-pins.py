#!/usr/bin/env python3
"""store-pins.py INDEX [--root DIR] [--check]: pins each package of a Package Store catalog (index.json) to its
manifest, the step before the catalog is signed (docs/RELEASING.md, The Package Store's catalog).

For every entry, the manifest it names (`manifest`, a path under DIR, by default the folder of INDEX) gives the
two pins Grimoire holds an install to (issue #426): `sha256`, the SHA-256 its artifact must have, and
`capabilities`, the permissions it declares, sorted. When the artifact itself is beside the manifest its bytes are
checked against the manifest's SHA-256 too. The entry's `version` must be the manifest's. INDEX is rewritten in
place (two-space JSON); with --check nothing is written, and the status is 1 when a pin is missing or stale.

The catalog is then signed on the maintainer's Mac: tools/sign-release.sh KEY INDEX writes INDEX.sig. A catalog
whose signature does not match is not used by Grimoire, and an entry without its pins is passed over.
"""
import argparse
import hashlib
import json
import os
import re
import sys


def manifest_fields(text):
    """(version, artifact path, artifact sha256, capabilities) of a package.yaml, read as the plain YAML
    manifests are written: top-level `key: value` lines, the `artifact:` block's indented ones, and
    `capabilities` as a flow list (`[a, b]`) or a block list (`- a` lines)."""
    version = path = sha = None
    caps = None
    block = None
    for raw in text.splitlines():
        line = raw.split(' #', 1)[0].rstrip()
        if not line.strip() or line.lstrip().startswith('#'):
            continue
        indent = len(line) - len(line.lstrip())
        s = line.strip()
        if indent == 0:
            block = None
            key, _, value = s.partition(':')
            value = value.strip().strip('"\'')
            if key == 'version':
                version = value
            elif key == 'artifact':
                block = 'artifact'
            elif key == 'capabilities':
                if value.startswith('['):
                    inner = value.strip('[]').strip()
                    caps = [c.strip().strip('"\'') for c in inner.split(',') if c.strip()] if inner else []
                else:
                    caps = []
                    block = 'capabilities'
        elif block == 'artifact':
            key, _, value = s.partition(':')
            value = value.strip().strip('"\'')
            if key == 'path':
                path = value
            elif key == 'sha256':
                sha = value.lower()
        elif block == 'capabilities' and s.startswith('- '):
            caps.append(s[2:].strip().strip('"\''))
    return version, path, sha, sorted(set(caps or []))


def pin(index_path, root, check):
    with open(index_path, encoding='utf-8') as f:
        catalog = json.load(f)
    problems = []
    changed = 0
    for entry in catalog.get('packages', []):
        pid = entry.get('id', '?')
        rel = entry.get('manifest', '')
        mpath = os.path.normpath(os.path.join(root, rel))
        if not rel or rel.startswith('/') or '..' in rel.split('/') or not os.path.isfile(mpath):
            problems.append('%s: no manifest at %s' % (pid, rel or '(none)'))
            continue
        with open(mpath, encoding='utf-8') as f:
            version, apath, sha, caps = manifest_fields(f.read())
        if not sha or not re.fullmatch(r'[0-9a-f]{64}', sha):
            problems.append('%s: its manifest gives no artifact sha256' % pid)
            continue
        if version != entry.get('version'):
            problems.append('%s: the catalog says version %s, its manifest %s' % (pid, entry.get('version'), version))
            continue
        if apath:
            art = os.path.normpath(os.path.join(os.path.dirname(mpath), apath))
            if os.path.isfile(art):
                with open(art, 'rb') as f:
                    if hashlib.sha256(f.read()).hexdigest() != sha:
                        problems.append('%s: %s does not have the SHA-256 its manifest gives' % (pid, apath))
                        continue
        if entry.get('sha256') != sha or entry.get('capabilities') != caps:
            changed += 1
            if check:
                problems.append('%s: its pins are missing or stale' % pid)
            entry['sha256'] = sha
            entry['capabilities'] = caps
    if problems:
        for p in problems:
            print('store-pins: ' + p, file=sys.stderr)
        return 1
    if not check and changed:
        with open(index_path, 'w', encoding='utf-8') as f:
            f.write(json.dumps(catalog, ensure_ascii=False, indent=2) + '\n')
    print('store-pins: %d package(s), %d pinned anew%s' % (len(catalog.get('packages', [])), changed, ' (checked only)' if check else ''))
    return 0


if __name__ == '__main__':
    p = argparse.ArgumentParser(description='Pin a Package Store catalog to its manifests.')
    p.add_argument('index')
    p.add_argument('--root', help='the folder the manifest paths are under (default: the folder of INDEX)')
    p.add_argument('--check', action='store_true', help='write nothing; status 1 when a pin is missing or stale')
    a = p.parse_args()
    sys.exit(pin(a.index, a.root or os.path.dirname(os.path.abspath(a.index)), a.check))
