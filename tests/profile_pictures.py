#!/usr/bin/env python3
"""The pictures of the profile page (docs/DESIGN.md, The profile page; issue #659), drawn by the program itself from the
made-up owner of tests/profile_fixture.py:

  the page in each layout and each theme at 1860x2480, the page as it is the first time it is opened in each theme, the
  third theme's with its text at 57 px to compare, and the page on a screen of 1404x1872 and on one held sideways, where
  it is shown smaller.

Usage: make headless, then python3 -I tests/profile_pictures.py OUT [NAME...]; NAME (retro-two, first-gothic, ...) makes that
one alone. Each run has a data root of its own in a temporary folder.
"""
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
BINARY = os.path.join(HERE, '..', 'build', 'host', 'grimoire-headless')
THEMES = ('classic', 'gothic', 'retro')

SCRIPT = """wait 100
tap library settings
wait 50
tap library profile
wait 50
expect screen is profile
waitfor profile.counting is 0
expect profile.left_off is
{turn}wait 100
shot {name}
"""


def pictures():
    """name: the fixture's options, the theme in use, what the run's environment has besides, whether it is held sideways"""
    out = {f'{t}-{l}': (['--layout', l], t, {}, False) for t in THEMES for l in ('two', 'board', 'column')}
    out.update({f'first-{t}': (['--library'], t, {}, False) for t in THEMES})
    out['retro-two-body-57'] = (['--layout', 'two'], 'retro', {'GRIMOIRE_SIM_PAGE_BODY': '57'}, False)
    for t in ('classic', 'retro'):
        out[f'{t}-two-1404x1872'] = (['--layout', 'two'], t, {'GRIMOIRE_SIM_SIZE': '1404x1872'}, False)
        out[f'{t}-two-sideways'] = (['--layout', 'two'], t, {}, True)
    return out


def make(name, options, theme, env, sideways, out):
    with tempfile.TemporaryDirectory() as tmp:
        root = os.path.join(tmp, 'root')
        subprocess.check_call([sys.executable, '-I', os.path.join(HERE, 'profile_fixture.py'), *options, root])
        with open(os.path.join(root, 'settings.ini'), 'w') as f:
            f.write(f'theme={theme}\n')
        script = os.path.join(tmp, 'page.qs')
        with open(script, 'w') as f:
            f.write(SCRIPT.format(name=name, turn='rotate 1\n' if sideways else ''))
        run = subprocess.run([BINARY], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                             env={**os.environ, 'GRIMOIRE_SCRIPT': script, 'GRIMOIRE_ROOT': root, 'GRIMOIRE_SHOTS': tmp, 'GRIMOIRE_LANG': 'en',
                                  'GRIMOIRE_SIM_TODAY': '2026-12-22', 'TZ': 'UTC', **env})
        if run.returncode != 0:
            return f'{name}: failed\n{run.stdout}'
        shutil.copy(os.path.join(tmp, f'{name}.png'), os.path.join(out, f'{name}.png'))
        return f'{name}: ' + '; '.join(line.split(' ', 1)[1] for line in run.stdout.splitlines() if ' profile: ' in line)


def main():
    out, names = sys.argv[1], sys.argv[2:]
    os.makedirs(out, exist_ok=True)
    todo = {n: p for n, p in pictures().items() if not names or n in names}
    with ThreadPoolExecutor(4) as pool:
        said = list(pool.map(lambda n: make(n, *todo[n], out), todo))
    print('\n'.join(said))
    return any(': failed' in s for s in said)


if __name__ == '__main__':
    sys.exit(main())
