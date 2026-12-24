#!/usr/bin/env python3
"""kindle/app/update.sh on the host, with KPM faked (a script keeping its feeds in a file and logging
every call). KPM installs only what Grimoire verified (issue #426): check says KPM is there and takes
Grimoire's remote feeds out of KPM (exit 3 no KPM, 4 the feeds will not list or go), and never refreshes,
searches or installs; install waits for the launcher to be gone, installs from the local feed Grimoire
wrote beside the verified package (grimoire/.cache/update/manifest.json), takes the feed and the package
away, starts Grimoire again (not inside KOReader), and leaves grimoire/.update-failed when there is no
verified update or KPM fails."""
import os
import subprocess
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, '..', 'kindle', 'app', 'update.sh')
OLD_PREVIEW = 'https://raw.githubusercontent.com/ganten1998/grimoire-scribe/kpm/preview/manifest.json'
STABLE = 'https://raw.githubusercontent.com/grimoire-notes/grimoire-scribe/kpm/stable/manifest.json'

FAKE_KPM = r'''#!/bin/sh
# A stand-in for KPM 0.2's CLI, as update.sh uses it.
D=$(dirname "$0")
echo "$*" >> "$D/calls"
[ "$1" = --fbink ] && shift
[ "$1" = -y ] && shift
case "$1" in
list-repo)
    [ -e "$D/fail-list" ] && { echo "Could not read the repositories"; exit 1; }
    echo "Repositories:"
    while read -r id url; do echo "  - $id - Grimoire $id ($url)"; done < "$D/repos"
    ;;
add-repo)
    [ -e "$D/fail-add" ] && exit 1
    case "$2" in
    file://*) id=$(sed -n 's/.*"id": "\([a-z]*\)".*/\1/p' "${2#file://}" | head -n 1) ;;
    *preview*) id=grimoirepreview ;;
    *) id=grimoirestable ;;
    esac
    echo "$id $2" >> "$D/repos"
    ;;
remove-repo) [ -e "$D/fail-remove" ] && { echo "Could not remove $2"; exit 1; }; grep -v "^$2 " "$D/repos" > "$D/repos.new"; mv "$D/repos.new" "$D/repos" ;;
update) [ -e "$D/offline" ] && exit 1; echo "Updated indexed packages." ;;
install)
    [ -e "$D/fail-install" ] && { echo "Failed to install all packages"; exit 1; }
    cp "$D/repos" "$D/repos-at-install"
    echo installed > "$D/installed"
    ;;
launch) echo launched > "$D/launched" ;;
esac
'''


def read(path):
    with open(path) as f:
        return f.read()


def write(path, text):
    with open(path, 'w') as f:
        f.write(text)


class UpdateScript(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix='upd-')
        self.kpm = os.path.join(self.tmp, 'kpm')
        write(self.kpm, FAKE_KPM)
        os.chmod(self.kpm, 0o755)
        write(os.path.join(self.tmp, 'repos'), '')
        self.root = os.path.join(self.tmp, 'grimoire')
        os.makedirs(self.root)
        self.env = dict(os.environ, GRIMOIRE_KPM=self.kpm, GRIMOIRE_ROOT=self.root)

    def tearDown(self):
        subprocess.run(['rm', '-rf', self.tmp])

    def run_script(self, *args, env=None):
        return subprocess.run(['sh', SCRIPT, *args], env=env or self.env, capture_output=True, text=True, timeout=60)

    def calls(self):
        p = os.path.join(self.tmp, 'calls')
        return read(p).split('\n')[:-1] if os.path.exists(p) else []

    def local_feed(self, channel='preview'):
        """What Grimoire writes once a package is verified: the package and its one-package feed."""
        d = os.path.join(self.root, '.cache', 'update')
        os.makedirs(d)
        write(os.path.join(d, 'manifest.json'), '{\n  "manifest_version": 2,\n  "id": "grimoire%s",\n  "packages": {}\n}\n' % channel)
        write(os.path.join(d, 'grimoire_9.0.1009_kindlehf.kpkg'), 'verified')
        return d

    def test_check_takes_grimoires_remote_feeds_out_of_kpm(self):
        write(os.path.join(self.tmp, 'repos'),
              'grimoirepreview %s\ngrimoirestable %s\nkual https://example.org/kual.json\n' % (OLD_PREVIEW, STABLE))
        for channel in ('preview', 'stable'):
            p = self.run_script('check', channel)
            self.assertEqual(p.returncode, 0, p.stderr)
            self.assertEqual(p.stdout, '')  # what the channel offers is Grimoire's to read, signed
        self.assertEqual(read(os.path.join(self.tmp, 'repos')), 'kual https://example.org/kual.json\n')
        # Nothing but the feeds' removal: no add, refresh, search or install.
        self.assertEqual(self.calls(), ['list-repo', 'remove-repo grimoirepreview', 'remove-repo grimoirestable', 'list-repo'])

    def test_failures_say_why(self):
        env = dict(self.env, GRIMOIRE_KPM=os.path.join(self.tmp, 'nothing'))
        self.assertEqual(self.run_script('check', 'preview', env=env).returncode, 3)
        open(os.path.join(self.tmp, 'fail-list'), 'w').close()
        p = self.run_script('check', 'preview')
        self.assertEqual(p.returncode, 4, p.stderr)
        self.assertIn('Could not read the repositories', p.stderr)
        os.remove(os.path.join(self.tmp, 'fail-list'))
        write(os.path.join(self.tmp, 'repos'), 'grimoirestable %s\n' % STABLE)
        open(os.path.join(self.tmp, 'fail-remove'), 'w').close()
        p = self.run_script('check', 'stable')
        self.assertEqual(p.returncode, 4, p.stderr)
        self.assertIn('Could not remove grimoirestable', p.stderr)
        self.assertEqual(self.run_script('check', 'beta').returncode, 2)
        self.assertNotIn('update', self.calls())
        self.assertFalse(os.path.exists(os.path.join(self.tmp, 'installed')))

    def test_install_waits_then_installs_the_verified_package_and_starts_grimoire_again(self):
        local = self.local_feed()
        write(os.path.join(self.tmp, 'repos'), 'grimoirepreview %s\n' % OLD_PREVIEW)
        # The launcher as on the Kindle: a process nobody here waits for (an orphan, reaped by init).
        pid = int(subprocess.run(['sh', '-c', 'sleep 1.5 >/dev/null 2>&1 & echo $!'], capture_output=True,
                                 text=True).stdout)
        t0 = time.time()
        p = self.run_script('install', str(pid), '')
        self.assertGreaterEqual(time.time() - t0, 1.2)  # not before the launcher was gone
        self.assertEqual(p.returncode, 0, p.stderr)
        feed = 'file://' + os.path.join(local, 'manifest.json')
        self.assertEqual(self.calls(), ['list-repo', 'remove-repo grimoirepreview', 'add-repo ' + feed, 'update',
                                        '--fbink -y install grimoire', 'list-repo', 'remove-repo grimoirepreview',
                                        'launch grimoire'])
        # KPM knew only the local feed as it installed; after, no Grimoire feed, no package, no failure.
        self.assertEqual(read(os.path.join(self.tmp, 'repos-at-install')), 'grimoirepreview %s\n' % feed)
        self.assertEqual(read(os.path.join(self.tmp, 'repos')), '')
        self.assertFalse(os.path.exists(local))
        self.assertFalse(os.path.exists(os.path.join(self.root, '.update-failed')))

    def test_with_no_verified_update_nothing_is_installed_and_it_is_told(self):
        p = self.run_script('install', '999999', '')
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertNotIn('--fbink -y install grimoire', self.calls())
        self.assertIn('launch grimoire', self.calls())
        self.assertIn('no verified update', read(os.path.join(self.root, '.update-failed')))

    def test_inside_koreader_nothing_starts_and_a_failure_is_left_to_tell(self):
        local = self.local_feed('stable')
        open(os.path.join(self.tmp, 'fail-install'), 'w').close()
        p = self.run_script('install', '999999', 'koreader')
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn('--fbink -y install grimoire', self.calls())
        self.assertNotIn('launch grimoire', self.calls())  # KOReader is back: no launch
        self.assertIn('Failed to install', read(os.path.join(self.root, '.update-failed')))
        self.assertFalse(os.path.exists(local))
        self.assertEqual(read(os.path.join(self.tmp, 'repos')), '')


if __name__ == '__main__':
    unittest.main()
