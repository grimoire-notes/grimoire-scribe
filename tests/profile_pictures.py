#!/usr/bin/env python3
"""The pictures of the profile page (docs/DESIGN.md, The profile page; issue #659), drawn by the program itself from the
made-up owner of tests/profile_fixture.py:

  the page in each layout and each theme at 1860x2480, the page as it is the first time it is opened in each theme, the
  third theme's with its text at 57 px to compare, and the page on a screen of 1404x1872 and on one held sideways, where
  it is shown smaller;
  with --arranging (issue #662) the page while its owner arranges it, each of its sheets and boxes, and the Library with the
  button that opens it, 01-... in the order they are met.

Usage: make headless, then python3 -I tests/profile_pictures.py [--arranging] OUT [NAME...]; NAME (retro-two, first-gothic,
06-add, ...) makes that one alone. Each run has a data root of its own in a temporary folder.
"""
import importlib.util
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
{turn}{steps}wait 100
shot {name}
"""
SMALL = {'GRIMOIRE_SIM_SIZE': '1404x1872'}


def written(text, left, foot, height):
    """The pen's steps for a line written by hand: from `left`, on the line at `foot`, its small letters `height` px high."""
    spec = importlib.util.spec_from_file_location('profile_fixture', os.path.join(HERE, 'profile_fixture.py'))
    fixture = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(fixture)
    steps, x = '', left
    for ch in text:
        wide, *parts = fixture.HAND[ch]
        for pts in parts:
            at = fixture.smooth([(x + (px + 0.14 * py) * height, foot - py * height) for px, py in pts], 6)
            steps += ''.join(f'pen {"down" if i == 0 else "move"} {px:.0f} {py:.0f}\n' for i, (px, py) in enumerate(at))
            steps += f'pen up {at[-1][0]:.0f} {at[-1][1]:.0f}\n'
        x += (wide + 0.1) * height
    return steps


def arranging():
    """The same as pictures(), with the steps from the page to what is shown."""
    page = ['--layout', 'two']
    on = 'tap profile arrange\nwait 600\n'
    tap = lambda name: f'tap profile {name}\nwait 300\n'
    home = 'tap profile close\nwait 600\nexpect screen is library\n'
    out = {f'0{i + 1}-arrange-{t}': (page, t, {}, False, on) for i, t in enumerate(THEMES)}
    out['04-block-picked-up'] = (page, 'gothic', {}, False, on + tap('grip.shelf'))
    out['05-sticker-selected'] = (page, 'gothic', {}, False, on + tap('sticker.3'))
    out['06-add'] = (page, 'gothic', {}, False, on + tap('x.featured') + tap('add'))
    out['07-layout'] = (page, 'gothic', {}, False, on + tap('layout'))
    out.update({f'{i + 8:02}-you-{t}': (page, t, {}, False, on + tap('masthead')) for i, t in enumerate(THEMES)})
    line = tap('masthead') + tap('you.hand') + 'pentap profile ink.clear\nwait 200\n' + written('Drawn in all w', 140, 1312, 100) + 'pen leave\nwait 1500\n'
    out['11-line-half-written'] = (page, 'gothic', {}, False, on + line)
    out['12-featured'] = (page, 'gothic', {}, False, on + tap('featured') + tap('work.2.off'))
    out['13-shelf'] = (page, 'gothic', {}, False, on + tap('shelf'))
    out['14-use-as-picture'] = (page, 'gothic', {}, False, on + tap('masthead') + tap('you.make'))
    out.update({f'{i + 15}-home-{t}': (page, t, {}, False, home) for i, t in enumerate(THEMES)})
    out['18-arrange-1404x1872'] = (page, 'gothic', SMALL, False, on)
    out['19-you-1404x1872'] = (page, 'gothic', SMALL, False, on + tap('masthead'))
    out['20-arrange-sideways'] = (page, 'gothic', {}, True, on)
    out['21-you-sideways'] = (page, 'gothic', {}, True, on + tap('masthead'))
    out['22-arrange-1872x1404'] = (page, 'gothic', SMALL, True, on)
    out['23-you-1872x1404'] = (page, 'gothic', SMALL, True, on + tap('masthead'))
    return out


def pictures():
    """name: the fixture's options, the theme in use, what the run's environment has besides, whether it is held sideways, and
    the steps from the page to the picture"""
    out = {f'{t}-{l}': (['--layout', l], t, {}, False, '') for t in THEMES for l in ('two', 'board', 'column')}
    out.update({f'first-{t}': (['--library'], t, {}, False, '') for t in THEMES})
    out['retro-two-body-57'] = (['--layout', 'two'], 'retro', {'GRIMOIRE_SIM_PAGE_BODY': '57'}, False, '')
    for t in ('classic', 'retro'):
        out[f'{t}-two-1404x1872'] = (['--layout', 'two'], t, SMALL, False, '')
        out[f'{t}-two-sideways'] = (['--layout', 'two'], t, {}, True, '')
    return out


def make(name, options, theme, env, sideways, steps, out):
    with tempfile.TemporaryDirectory() as tmp:
        root = os.path.join(tmp, 'root')
        subprocess.check_call([sys.executable, '-I', os.path.join(HERE, 'profile_fixture.py'), *options, root])
        with open(os.path.join(root, 'settings.ini'), 'w') as f:
            f.write(f'theme={theme}\n')
        script = os.path.join(tmp, 'page.qs')
        with open(script, 'w') as f:
            f.write(SCRIPT.format(name=name, turn='rotate 1\nwait 300\n' if sideways else '', steps=steps))
        run = subprocess.run([BINARY], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                             env={**os.environ, 'GRIMOIRE_SCRIPT': script, 'GRIMOIRE_ROOT': root, 'GRIMOIRE_SHOTS': tmp, 'GRIMOIRE_LANG': 'en',
                                  'GRIMOIRE_SIM_TODAY': '2026-12-22', 'TZ': 'UTC', **env})
        if run.returncode != 0:
            return f'{name}: failed\n{run.stdout}'
        shutil.copy(os.path.join(tmp, f'{name}.png'), os.path.join(out, f'{name}.png'))
        return f'{name}: ' + '; '.join(line.split(' ', 1)[1] for line in run.stdout.splitlines() if ' profile: ' in line)


def main():
    args = sys.argv[1:]
    kind = arranging if args[0] == '--arranging' else pictures
    out, *names = args[1:] if kind is arranging else args
    os.makedirs(out, exist_ok=True)
    todo = {n: p for n, p in kind().items() if not names or n in names}
    with ThreadPoolExecutor(4) as pool:
        said = list(pool.map(lambda n: make(n, *todo[n], out), todo))
    print('\n'.join(said))
    return any(': failed' in s for s in said)


if __name__ == '__main__':
    sys.exit(main())
