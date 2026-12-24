#!/usr/bin/env python3
"""The pictures of the profile page (docs/DESIGN.md, The profile page; issue #659), drawn by the program itself from the
made-up owner of tests/profile_fixture.py:

  the page in each layout and each theme at 1860x2480, the page as it is the first time it is opened in each theme, the
  third theme's with its text at 57 px to compare, and the page on a screen of 1404x1872 and on one held sideways, where
  it is shown smaller;
  with --arranging (issue #662) the page while its owner arranges it, each of its sheets and boxes, and the Library with the
  button that opens it, 01-... in the order they are met, in each theme; and from 20-... on in one, at 1404x1872 and sideways;
  with --card the calling card: its sheet and what is chosen for it in each theme, both held sideways and on a screen of
  1236x1648, and the three sizes of the card one under another in each theme.

Usage: make headless, then python3 -I tests/profile_pictures.py [--arranging|--card] OUT [NAME...]; NAME (retro-two, first-gothic,
04-add-gothic, ...) makes that one alone. Each run has a data root of its own in a temporary folder.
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
    """The same as pictures(), with the steps from the page to what is shown: each state in every theme, then what is only to be
    seen once, and the small screen and both held sideways."""
    page = ['--layout', 'two']
    on = 'tap profile arrange\nwait 600\n'
    tap = lambda *names: ''.join(f'tap profile {name}\nwait 300\n' for name in names)
    rest = 'pen leave\nwait 1500\n'
    home = 'tap profile close\nwait 600\nexpect screen is library\n'
    line = tap('masthead', 'you.hand') + 'pentap profile ink.clear\nwait 200\n' + written('Drawn in all w', 107, 1294, 81) + rest
    rubbed = 'pentap profile ink.erase\nwait 200\npen down profile ink.20.30\npen move profile ink.40.34\npen up profile ink.60.30\n' + rest
    states = [
        ('arrange', on),
        ('block-picked', on + tap('grip.shelf')),
        ('sticker-picked', on + tap('sticker.3')),
        ('add', on + tap('x.featured') + 'wait 3500\n' + tap('add')),
        ('layout', on + tap('layout')),
        ('start-over', on + tap('layout', 'startover')),
        ('you', on + tap('masthead')),
        ('you-draw', on + tap('masthead', 'you.draw')),
        ('line-half-written', on + line),
        ('note-erasing', on + tap('note') + rubbed),
        ('picture-box', on + tap('masthead', 'you.draw', 'you.make')),
        ('typed-line', on + tap('masthead', 'you.line')),
        ('featured', on + tap('featured', 'work.2.off')),
        ('featured-from', on + tap('featured', 'work.2.off', 'work.add')),
        ('shelf', on + tap('shelf', 'book.6')),
        ('ledger', on + tap('ledger', 'ledger.mostly')),
        ('use-as-picture', on + tap('masthead', 'you.make')),
        ('home', home),
        ('home-card', on + tap('masthead', 'you.off', 'sheet.done', 'done') + 'wait 600\n' + home),
    ]
    out = {f'{i + 1:02}-{name}-{t}': (page, t, {}, False, steps) for i, (name, steps) in enumerate(states) for t in THEMES}
    state = dict(states)
    n = len(states) + 1
    for size, env, sideways, shown in (
            ('1404x1872', SMALL, False, ('arrange', 'block-picked', 'sticker-picked', 'layout', 'you', 'note-erasing', 'use-as-picture', 'home')),
            ('2480x1860', {}, True, ('arrange', 'block-picked', 'layout', 'you', 'note-erasing', 'use-as-picture', 'home')),
            ('1872x1404', SMALL, True, ('arrange', 'add', 'layout', 'you', 'featured', 'note-erasing', 'home'))):
        for name in shown:
            out[f'{n:02}-{name}-gothic-{size}'] = (page, 'gothic', env, sideways, state[name])
            n += 1
    return out


def card():
    """The same as pictures(): My card and Choose."""
    page = ['--layout', 'two']
    mine = 'tap profile card\nwait 300\n'
    choose = mine + 'tap profile card.choose\nwait 300\n'
    small = {'GRIMOIRE_SIM_SIZE': '1236x1648'}
    sizes = {'GRIMOIRE_SIM_CARD_SIZES': '1'}
    out = {f'{name}-{t}': (page, t, env, False, steps) for name, env, steps in (('card', {}, mine), ('choose', {}, choose), ('sizes', sizes, mine)) for t in THEMES}
    for name, steps in (('card', mine), ('choose', choose)):
        out[f'{name}-gothic-sideways'] = (page, 'gothic', {}, True, steps)
        out[f'{name}-gothic-1236x1648'] = (page, 'gothic', small, False, steps)
        out[f'{name}-classic-1648x1236'] = (page, 'classic', small, True, steps)
    # (the page with its two buttons, and the card of a page with little on it)
    out['page-gothic'] = (page, 'gothic', {}, False, '')
    out['page-gothic-sideways'] = (page, 'gothic', {}, True, '')
    out['card-first-gothic'] = (['--library'], 'gothic', {}, False, mine)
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
    kind = {'--arranging': arranging, '--card': card}.get(args[0], pictures)
    out, *names = args if kind is pictures else args[1:]
    os.makedirs(out, exist_ok=True)
    todo = {n: p for n, p in kind().items() if not names or n in names}
    with ThreadPoolExecutor(4) as pool:
        said = list(pool.map(lambda n: make(n, *todo[n], out), todo))
    print('\n'.join(said))
    return any(': failed' in s for s in said)


if __name__ == '__main__':
    sys.exit(main())
