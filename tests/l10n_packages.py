#!/usr/bin/env python3
# The fixture of tests/l10n/packages.qs: a Timer widget 1.0.0 whose repository (https://store.test/..., which
# tests/store-curl/curl answers from package-store-served) holds 1.1.0, written by another author, beside an app that
# was installed by hand (tests/fixtures/package-updates, copied in first). Usage: l10n_packages.py DATA_ROOT
import json
import os
import runpy
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
MANIFEST = 'packages/com.example.timer/package.yaml'

root = sys.argv[1]
runpy.run_path(os.path.join(HERE, 'store_consent.py'))  # (Timer 1.1.0 served, saved data for the installed one)
served = os.path.join(root, 'package-store-served', 'assets', MANIFEST)
with open(served, encoding='utf-8') as f:
    manifest = f.read()
assert '\nauthor: Jane Doe\n' in manifest
with open(served, 'w', encoding='utf-8') as f:
    f.write(manifest.replace('\nauthor: Jane Doe\n', '\nauthor: John Roe\n'))
index = os.path.join(root, 'packages', 'index.json')
with open(index, encoding='utf-8') as f:
    installed = f.read()
assert 'https://example.org/timer.yaml' in installed
installed = installed.replace('https://example.org/timer.yaml', 'https://store.test/' + MANIFEST)
json.loads(installed)
with open(index, 'w', encoding='utf-8') as f:
    f.write(installed)
