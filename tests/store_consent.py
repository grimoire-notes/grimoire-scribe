#!/usr/bin/env python3
# The served Package Store of tests/scenarios/z_package_consent.qs, in package-store-served of the data root (where
# tests/store-curl/curl answers from): the fixture catalog (tests/fixtures/package-store) with Timer at 1.1.0, its
# manifest and its artifact served, re-pinned and signed with the test key (tests/sign_fixture.py). The Timer the
# scenario copied in (tests/fixtures/widgetpkg, 1.0.0 from example.org) is given saved data, so the trust page has
# data of another source to tell about. Usage: store_consent.py DATA_ROOT
import json
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import sign_fixture  # noqa: E402

root = sys.argv[1]
served = os.path.join(root, 'package-store-served')
shutil.copytree(os.path.join(HERE, 'fixtures', 'package-store', 'package-store'), served, dirs_exist_ok=True)
timer = os.path.join(served, 'assets', 'packages', 'com.example.timer')
with open(os.path.join(timer, 'package.yaml'), encoding='utf-8') as f:
    manifest = f.read()
assert '\nversion: 1.0.0\n' in manifest
with open(os.path.join(timer, 'package.yaml'), 'w', encoding='utf-8') as f:
    f.write(manifest.replace('\nversion: 1.0.0\n', '\nversion: 1.1.0\n'))
with open(os.path.join(timer, 'timer.bin'), 'wb') as f:
    f.write(b'test')  # the manifest's sha256 is this
index = os.path.join(served, 'index.json')
with open(index, encoding='utf-8') as f:
    catalog = json.load(f)
for e in catalog['packages']:
    if e['id'] == 'com.example.timer':
        e['version'] = '1.1.0'
with open(index, 'w', encoding='utf-8') as f:
    f.write(json.dumps(catalog, ensure_ascii=False, indent=2) + '\n')
sign_fixture.sign_file(index)
state = os.path.join(root, 'packages', 'widgets', 'com.example.timer', 'state')
os.makedirs(state, exist_ok=True)
with open(os.path.join(state, 'settings.json'), 'w') as f:
    f.write('{}\n')
