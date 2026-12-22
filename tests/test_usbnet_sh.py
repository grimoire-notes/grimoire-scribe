#!/usr/bin/env python3
"""kindle/app/usbnet.sh on the host, against a kernel made of files: a fake /sys and /proc, and stand-ins for the
tools that act on them (tests/usbnet), which refuse what configfs and the module loader refuse. Checks that "up"
builds the adapter as Windows and macOS need it, that it leaves the USB port to whoever has it, that the watcher
gives a computer its address and takes it back, and above all that every way it can end (down, twice, in the middle
of "up", a kill at each of its steps, a tool that hangs, the Kindle's USB service waking, Grimoire killed) leaves the
port, the modules, the firewall and the processes as they were. No device and no network of this computer is touched."""
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, '..', 'kindle', 'app', 'usbnet.sh')
SHIMS = os.path.join(HERE, 'usbnet')
MACS = '02:11:22:33:44:55 06:66:77:88:99:aa'
VOLUMD = '4242'


def read(path):
    with open(path) as f:
        return f.read()


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as f:
        f.write(text)


class UsbNet(unittest.TestCase):
    shell = 'sh'

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix='usbnet-')
        self.sys = os.path.join(self.tmp, 'root')
        self.run_dir = os.path.join(self.tmp, 'tmp')
        self.state = os.path.join(self.tmp, 'shim')
        self.data = os.path.join(self.tmp, 'grimoire')
        self.calls = os.path.join(self.tmp, 'calls')
        for d in (self.run_dir, self.data, self.path('sys/module/ext4'), self.path('sys/class/udc/11211000.usb')):
            os.makedirs(d)
        write(self.calls, '')
        # The Scribe as it is while Grimoire runs: the system's gadget is there and off the port, volumd is paused.
        write(self.path('sys/kernel/config/usb_gadget/mtpgadget/UDC'), '\n')
        write(self.path('sys/class/net/wlan0/carrier'), '1\n')
        write(self.path('proc/net/route'), 'Iface\tDestination\tGateway\nwlan0\t0001A8C0\t00000000\n')
        write(self.path('proc/net/arp'), 'IP address HW type Flags HW address Mask Device\n')
        write(os.path.join(self.state, 'addr/wlan0'), '192.168.1.40\n')
        write(os.path.join(self.state, 'iptables'), '-i wlan0 -p tcp --dport 8090 -j ACCEPT\n')
        self.volumd('T')
        self.script = os.path.join(self.tmp, 'app/usbnet.sh')  # (a copy: its processes are told by the folder)
        os.makedirs(os.path.dirname(self.script))
        shutil.copy(SCRIPT, self.script)
        path = os.path.join(self.tmp, 'bin')
        os.makedirs(path)
        for f in os.listdir(SHIMS):
            os.symlink(os.path.join(SHIMS, f), os.path.join(path, f))
        os.symlink(shutil.which(self.shell), os.path.join(path, 'sh'))
        self.env = dict(os.environ, PATH=path + ':/usr/bin:/bin:/usr/sbin:/sbin', GRIMOIRE_SYSROOT=self.sys,
                        GRIMOIRE_TMP=self.run_dir, GRIMOIRE_ROOT=self.data, GRIMOIRE_USB_MAC=MACS,
                        GRIMOIRE_USB_TICK='0.1', SHIM_LOG=self.calls, SHIM_STATE=self.state)
        for k in list(self.env):
            if k.startswith('FAKE_'):
                del self.env[k]
        self.before = self.world()

    def tearDown(self):
        for pid, _ in self.processes():
            os.kill(pid, signal.SIGKILL)
        shutil.rmtree(self.tmp, ignore_errors=True)

    # ---- the world ----

    def path(self, p):
        return os.path.join(self.sys, p)

    def volumd(self, state):
        if state:
            write(os.path.join(self.state, 'pidof/volumd'), VOLUMD + '\n')
            write(self.path('proc/%s/stat' % VOLUMD), '%s (volumd) %s 1 700 700 0 -1\n' % (VOLUMD, state))
        else:
            write(os.path.join(self.state, 'pidof/volumd'), '')
            shutil.rmtree(self.path('proc/' + VOLUMD), ignore_errors=True)

    def world(self):
        """Every file and link of the fake kernel, the addresses, the firewall and Grimoire's own leavings."""
        seen = {}
        for top in (self.sys, os.path.join(self.state, 'addr'), self.run_dir):
            for base, dirs, files in os.walk(top):
                for d in dirs:
                    p = os.path.join(base, d)
                    seen[p] = os.readlink(p) if os.path.islink(p) else 'folder'
                for f in files:
                    p = os.path.join(base, f)
                    seen[p] = os.readlink(p) if os.path.islink(p) else read(p)
        seen['firewall'] = read(os.path.join(self.state, 'iptables'))
        return {k: v for k, v in seen.items() if '/proc/' not in k}

    def processes(self):
        """This test's own processes, by its scratch folder in their command line."""
        out = subprocess.run(['ps', '-axo', 'pid=,command='], stdout=subprocess.PIPE, text=True, check=True).stdout
        rows = [line.split(None, 1) for line in out.splitlines()]
        return [(int(r[0]), r[1]) for r in rows if len(r) == 2 and self.tmp in r[1]]

    def servers(self):
        return [(p, c) for p, c in self.processes() if 'udhcpd -f ' + self.run_dir in c]

    def watchers(self):
        return [c for _, c in self.processes() if c.endswith(' watch')]

    def run_it(self, *args, **more):
        timeout = more.pop('timeout', 25)
        p = subprocess.run([self.shell, self.script, *args], env=dict(self.env, **more), stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=timeout)
        self.assertEqual(p.stderr, '')
        self.code = p.returncode
        report = dict(line.split('=', 1) for line in p.stdout.splitlines())
        # (which process the watcher is: in every report of an adapter that is up, and in no other)
        self.watcher = report.pop('watcher', None)
        self.assertEqual(self.watcher is not None, report.get('state') == 'up' and args[0] in ('up', 'status'), report)
        return report

    def spawn(self, *args, **more):
        return subprocess.Popen([self.shell, self.script, *args], env=dict(self.env, **more), stdin=subprocess.DEVNULL,
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)

    def until(self, what, test, seconds=10):
        end = time.monotonic() + seconds
        while not test():
            if time.monotonic() > end:
                self.fail('waited %d s for: %s\ncalls:\n%s\nlog:\n%s' % (seconds, what, read(self.calls), self.log()))
            time.sleep(0.02)

    def log(self):
        p = os.path.join(self.data, 'grimoire.log')
        return read(p) if os.path.exists(p) else ''

    def firewall(self):
        return read(os.path.join(self.state, 'iptables')).splitlines()

    def address(self, name):
        p = os.path.join(self.state, 'addr', name)
        return read(p).strip() if os.path.exists(p) else None

    def carrier(self, name, on):
        write(self.path('sys/class/net/%s/carrier' % name), '1\n' if on else '0\n')

    def gadget(self, p):
        return self.path('sys/kernel/config/usb_gadget/grimoire/' + p)

    def as_it_was(self, note=''):
        after = self.world()
        self.assertEqual({k: v for k, v in after.items() if self.before.get(k) != v}, {}, 'left behind ' + note)
        self.assertEqual({k: v for k, v in self.before.items() if after.get(k) != v}, {}, 'taken away ' + note)
        self.assertEqual(self.servers() + self.watchers(), [], 'still running ' + note)
        # (a tool that a killed run had called may still be on its way out)
        self.until('everything has ended ' + note, lambda: not self.processes(), 3)

    def plugged(self, name='usb1'):
        """up, and a computer on the cable that chose the interface's configuration and got its address"""
        self.assertEqual(self.run_it('up', '8090')['state'], 'up')
        self.carrier(name, True)
        write(os.path.join(self.state, 'lease'), '')
        self.until('the computer has its address', lambda: self.run_it('status').get('lease') == '1')

    # ---- what it makes ----

    def test_the_adapter_is_built_for_windows_and_for_macos(self):
        self.assertEqual(self.run_it('up', '8090'), {'state': 'up', 'link': '0', 'lease': '0'})
        self.assertEqual(self.code, 0)
        for name, value in {
                'UDC': '11211000.usb', 'idVendor': '0x1d6b', 'idProduct': '0x0104', 'bcdUSB': '0x0200',
                'bcdDevice': '0x0100', 'bDeviceClass': '0xEF', 'bDeviceSubClass': '0x02', 'bDeviceProtocol': '0x01',
                'strings/0x409/manufacturer': 'Grimoire', 'strings/0x409/product': 'Kindle',
                'functions/rndis.u/os_desc/interface.rndis/compatible_id': 'RNDIS',
                'functions/rndis.u/os_desc/interface.rndis/sub_compatible_id': '5162001',
                'os_desc/use': '1', 'os_desc/b_vendor_code': '0xcd', 'os_desc/qw_sign': 'MSFT100',
                'configs/c.1/strings/0x409/configuration': 'RNDIS',
                'configs/c.2/strings/0x409/configuration': 'CDC ECM',
                'functions/rndis.u/host_addr': MACS.split()[0], 'functions/rndis.u/dev_addr': MACS.split()[1],
                'functions/ecm.u/host_addr': MACS.split()[0], 'functions/ecm.u/dev_addr': MACS.split()[1]}.items():
            self.assertEqual(read(self.gadget(name)).strip(), value, name)
        for link, to in {'configs/c.1/rndis.u': 'functions/rndis.u', 'configs/c.2/ecm.u': 'functions/ecm.u',
                         'os_desc/c.1': 'configs/c.1'}.items():
            self.assertEqual(os.readlink(self.gadget(link)), self.gadget(to))
        self.assertFalse(os.path.exists(self.gadget('strings/0x409/serialnumber')))
        # Nothing is open and no server runs before a computer is there; the system's gadget is not touched.
        self.assertEqual(self.firewall(), ['-i wlan0 -p tcp --dport 8090 -j ACCEPT'])
        self.assertNotIn('udhcpd', read(self.calls).replace('pidof udhcpd', ''))
        self.assertEqual(self.run_it('down'), {'state': 'off'})
        self.as_it_was()

    def test_a_computer_gets_an_address_a_port_and_no_way_out(self):
        self.plugged('usb1')
        self.assertEqual(self.run_it('status'), {'state': 'up', 'link': '1', 'lease': '1', 'interface': 'usb1',
                                                 'address': '192.168.15.244'})
        self.assertEqual(self.address('usb1'), '192.168.15.244')
        conf = read(os.path.join(self.run_dir, 'grimoire-usbnet/udhcpd.conf')).splitlines()
        self.assertIn('start 192.168.15.200', conf)
        self.assertIn('end 192.168.15.200', conf)
        self.assertIn('interface usb1', conf)
        self.assertIn('max_leases 1', conf)
        self.assertIn('option lease 300', conf)
        self.assertEqual([c for c in conf if 'router' in c or 'dns' in c or 'domain' in c], [])
        self.assertEqual(self.firewall(), ['-i usb1 -p udp --dport 67 -j ACCEPT', '-i usb1 -p tcp --dport 8090 -j ACCEPT',
                                           '-i wlan0 -p tcp --dport 8090 -j ACCEPT'])
        self.assertEqual(self.run_it('down'), {'state': 'off'})
        self.as_it_was()
        # The log names the interfaces, and no address of any kind.
        self.assertIn('a computer is on the cable (usb1)', self.log())
        self.assertEqual(re.findall(r'(?:[0-9]+\.){3}[0-9]+|(?:[0-9a-f]{2}:){3}', re.sub(r' \d\d:\d\d:\d\d ', ' ', self.log())), [])

    def test_the_arp_table_tells_of_a_computer_with_an_address_of_its_own(self):
        self.run_it('up', '8090')
        self.carrier('usb0', True)
        self.until('the link', lambda: self.run_it('status')['link'] == '1')
        with open(self.path('proc/net/arp'), 'a') as f:
            f.write('192.168.15.200 0x1 0x2 02:11:22:33:44:55 * usb0\n')
        self.until('the computer is met', lambda: self.run_it('status')['lease'] == '1')

    def test_unplugged_and_plugged_again_on_the_other_configuration(self):
        self.plugged('usb1')
        self.carrier('usb1', False)
        self.until('the address is taken back', lambda: self.run_it('status')['link'] == '0')
        self.assertEqual(self.firewall(), ['-i wlan0 -p tcp --dport 8090 -j ACCEPT'])
        self.assertIsNone(self.address('usb1'))
        self.assertEqual(self.servers(), [])
        self.carrier('usb0', True)
        self.until('the other interface has it', lambda: self.run_it('status').get('interface') == 'usb0')
        self.until('the computer has its address', lambda: self.run_it('status')['lease'] == '1')
        self.assertEqual(self.firewall()[:2], ['-i usb0 -p udp --dport 67 -j ACCEPT', '-i usb0 -p tcp --dport 8090 -j ACCEPT'])
        self.run_it('down')
        self.as_it_was()

    def test_a_kindle_in_the_same_network_uses_the_next_one(self):
        write(os.path.join(self.state, 'addr/wlan0'), '192.168.15.31\n')
        self.before = self.world()
        self.plugged('usb1')
        self.assertEqual(self.run_it('status')['address'], '192.168.16.244')
        self.assertIn('start 192.168.16.200', read(os.path.join(self.run_dir, 'grimoire-usbnet/udhcpd.conf')))
        self.run_it('down')
        self.as_it_was()

    def test_wifi_that_joins_the_same_network_later_moves_the_cable(self):
        self.plugged('usb1')
        with open(self.path('proc/net/route'), 'a') as f:
            f.write('wlan0\t000FA8C0\t00000000\n')
        self.until('the cable moves', lambda: self.run_it('status').get('address') == '192.168.16.244')
        self.run_it('down')
        self.as_it_was()

    def test_a_server_that_died_is_started_again(self):
        self.run_it('up', '8090')
        self.carrier('usb1', True)
        self.until('a server', lambda: self.servers())
        first = self.servers()[0][0]
        os.kill(first, signal.SIGKILL)
        self.until('another', lambda: [p for p, _ in self.servers() if p != first])
        self.run_it('down')
        self.as_it_was()

    def test_a_server_that_died_after_the_lease_is_started_again(self):
        self.plugged('usb1')
        first = self.servers()[0][0]
        os.kill(first, signal.SIGKILL)
        self.until('another', lambda: [p for p, _ in self.servers() if p != first])
        self.assertEqual(self.run_it('status')['lease'], '1')
        # (it finds the lease the first one wrote down: it need not refuse the computer its address)
        self.assertGreater(os.path.getsize(os.path.join(self.run_dir, 'grimoire-usbnet/leases')), 8)
        # One that will not stay is not started every second for as long as the cable is in.
        write(os.path.join(self.state, 'no-server'), '')
        started = read(self.calls).count('udhcpd -f ')
        os.kill(self.servers()[0][0], signal.SIGKILL)
        self.until('it is tried again', lambda: read(self.calls).count('udhcpd -f ') > started)
        time.sleep(3)  # (some 25 of the watcher's rounds)
        self.assertLess(read(self.calls).count('udhcpd -f ') - started, 12)
        self.run_it('down')
        self.as_it_was()

    def test_the_report_names_the_watcher(self):
        """Grimoire looks whether that process is there (usbnet.rs), and asks for the status when it is not."""
        self.plugged('usb1')
        self.assertEqual([p for p, c in self.processes() if c.endswith(' watch')], [int(self.watcher)])
        self.run_it('up', '8090')  # (up already: the same one)
        self.assertEqual([p for p, c in self.processes() if c.endswith(' watch')], [int(self.watcher)])
        os.kill(int(self.watcher), signal.SIGKILL)
        self.until('it is gone', lambda: not self.watchers())
        self.assertEqual(self.run_it('status'), {'state': 'off'})
        self.assertEqual(self.run_it('down'), {'state': 'off'})
        self.as_it_was()

    def ended_unwaited(self, pid):
        """A process that has ended and that its parent has not waited for: a signal still reaches it."""
        write(self.path('proc/%d/stat' % pid), '%d (sh) Z 1 1 1 0 -1\n' % pid)

    def test_a_process_that_ended_and_was_not_waited_for_does_not_run(self):
        self.plugged('usb1')
        first = self.servers()[0][0]
        self.ended_unwaited(first)
        self.until('another server', lambda: [p for p, _ in self.servers() if p != first])
        # ... nor does one of this script's runs hold the lock (Grimoire ended it): a "down" goes on at once
        run = subprocess.Popen(['/bin/sh', '-c', 'read -r forever', 'usbnet.sh up'], stdin=subprocess.PIPE)
        os.symlink('is-%d' % run.pid, os.path.join(self.run_dir, 'grimoire-usbnet.lock'))
        self.ended_unwaited(run.pid)
        self.assertEqual(self.run_it('down'), {'state': 'off'})
        self.assertNotIn('a run is stuck', self.log())
        self.assertIsNone(run.poll())
        run.communicate()
        self.as_it_was()

    # ---- who has the port ----

    def refused(self, reason, **more):
        report = self.run_it('up', '8090', **more)
        self.assertEqual(report, {'state': 'refused', 'reason': reason})
        self.assertEqual(self.code, 3)
        self.assertIn('no USB network: ', self.log())
        self.assertEqual(self.run_it('status'), {'state': 'off'})
        self.as_it_was()

    def test_a_port_in_use_is_left_alone(self):
        write(self.path('sys/kernel/config/usb_gadget/mtpgadget/UDC'), '11211000.usb\n')
        self.before = self.world()
        self.refused('busy')
        self.assertNotIn('modprobe', read(self.calls))

    def test_volumd_awake_keeps_the_port(self):
        for state in 'RSD':
            self.volumd(state)
            self.refused('busy')
        self.assertNotIn('modprobe', read(self.calls))
        # one that cannot be read is taken as awake
        shutil.rmtree(self.path('proc/' + VOLUMD))
        self.refused('busy')

    def test_a_kindle_without_volumd_has_a_free_port(self):
        self.volumd(None)
        self.assertEqual(self.run_it('up', '8090')['state'], 'up')
        self.run_it('down')
        self.as_it_was()

    def test_another_usb_network_is_left_alone(self):
        write(self.path('sys/class/net/usb0/carrier'), '1\n')
        self.before = self.world()
        self.refused('usbnet')
        # one made through configfs, as this script's is: its gadget is on the port too
        write(self.path('sys/kernel/config/usb_gadget/g1/UDC'), '11211000.usb\n')
        self.before = self.world()
        self.refused('usbnet')
        self.assertNotIn('modprobe', read(self.calls))

    def test_a_kernel_without_the_parts(self):
        self.refused('unsupported', FAKE_NO_MODULE='usb_f_rndis')
        self.refused('unsupported', FAKE_NO_MODULE='usb_f_ecm')
        self.refused('unsupported', FAKE_NO_FUNCTION='rndis')
        self.refused('unsupported', FAKE_NO_FUNCTION='ecm')
        self.refused('busy', FAKE_UDC_BUSY='1')
        os.rmdir(self.path('sys/class/udc/11211000.usb'))
        self.before = self.world()
        self.refused('unsupported')
        os.makedirs(self.path('sys/class/udc/11211000.usb'))
        shutil.rmtree(self.path('sys/kernel/config/usb_gadget'))
        self.before = self.world()
        write(self.calls, '')
        self.refused('unsupported')
        self.assertNotIn('modprobe', read(self.calls))

    def test_a_kernel_with_the_parts_built_in(self):
        for m in ('usb_f_rndis', 'usb_f_ecm'):
            self.assertEqual(self.run_it('up', '8090', FAKE_NO_MODULE=m, FAKE_BUILT_IN='1')['state'], 'up')
            self.run_it('down')
            self.as_it_was()

    def test_volumd_waking_ends_it_at_once(self):
        self.plugged('usb1')
        self.volumd('S')
        self.until('the port is given back', lambda: not os.path.exists(self.gadget('')))
        self.until('all is undone', lambda: self.run_it('status') == {'state': 'off', 'reason': 'busy'})
        self.until('the watcher ends', lambda: not self.watchers())
        os.unlink(os.path.join(self.run_dir, 'grimoire-usbnet.why'))
        self.as_it_was()
        # and the next Live view starts with a clean slate
        self.volumd('T')
        self.assertEqual(self.run_it('up', '8090')['state'], 'up')
        self.run_it('down')
        self.assertEqual(self.run_it('status'), {'state': 'off'})
        self.as_it_was()

    def test_an_adapter_taken_off_the_port_is_undone(self):
        self.plugged('usb1')
        write(self.gadget('UDC'), '\n')
        self.until('all is undone', lambda: self.run_it('status') == {'state': 'off', 'reason': 'failed'})
        self.until('the watcher ends', lambda: not self.watchers())
        self.run_it('down')
        self.as_it_was()

    def test_an_undoing_that_hangs_holds_nobody_up(self):
        self.plugged('usb1')
        began = time.monotonic()
        self.assertEqual(self.run_it('stop-owned', FAKE_HANG='rmmod'), {'state': 'up'})
        self.assertEqual(self.code, 1)
        self.assertLess(time.monotonic() - began, 15)  # (what Grimoire gives a "down": usbnet.rs, limit)
        self.assertFalse(os.path.exists(self.gadget('')))  # (the port was the first thing to go)
        self.assertEqual(self.run_it('down'), {'state': 'off'})
        self.until('the tool that hung ends', lambda: not self.processes(), 40)
        self.as_it_was()

    def test_an_iptables_that_is_busy_leaves_no_rule_behind(self):
        """Another iptables (the launcher's own, as Grimoire ends) holds the kernel's lock as the rules are to go."""
        lock = os.path.join(self.state, 'xtables.lock')
        self.plugged('usb1')
        os.symlink(str(os.getpid()), lock)
        down = self.spawn('down')
        self.until('it is refused', lambda: '--dport 8090 -j ACCEPT (busy)' in read(self.calls))
        os.unlink(lock)
        self.assertEqual(down.communicate(timeout=25)[0], 'state=off\n')
        self.assertNotIn('did not go', self.log())
        self.as_it_was()
        # One that is never free: it is said, and the rest goes all the same.
        self.plugged('usb1')
        os.symlink(str(os.getpid()), lock)
        self.assertEqual(self.run_it('down'), {'state': 'off'})
        self.assertIn("the firewall's rule for tcp 8090 on usb1 did not go", self.log())
        self.assertIn("the firewall's rule for udp 67 on usb1 did not go", self.log())
        self.assertFalse(os.path.exists(self.gadget('')))

    def test_an_adapter_that_does_not_come_apart_is_known_for_its_own(self):
        """What is left keeps its record: a later run finishes, and "up" does not take it for another's network."""
        self.plugged('usb1')
        stuck = {'FAKE_STUCK': 'functions/ecm.u'}
        self.assertEqual(self.run_it('stop-owned', **stuck), {'state': 'off'})
        self.assertEqual(read(self.gadget('UDC')).strip(), '', 'the port is free all the same')
        self.assertEqual(self.firewall(), ['-i wlan0 -p tcp --dport 8090 -j ACCEPT'])
        self.assertEqual(self.servers() + self.watchers(), [])
        self.assertIn('could not be taken apart', self.log())
        self.assertNotIn('the USB port is as it was', self.log())
        self.assertEqual(self.run_it('status'), {'state': 'off'})
        self.assertEqual(self.run_it('up', '8090', **stuck), {'state': 'refused', 'reason': 'failed'})
        self.assertEqual(self.run_it('stop-owned'), {'state': 'off'})
        self.assertIn('the USB port is as it was', self.log())
        self.as_it_was()

    def test_only_its_own_modules_go(self):
        for m in ('u_ether', 'usb_f_ecm'):
            os.makedirs(self.path('sys/module/' + m))
        self.before = self.world()
        self.run_it('up', '8090')
        self.assertTrue(os.path.isdir(self.path('sys/module/usb_f_rndis')))
        self.run_it('down')
        self.as_it_was()
        self.assertNotIn('modprobe usb_f_ecm', read(self.calls))
        self.assertNotIn('rmmod usb_f_ecm', read(self.calls))
        self.assertNotIn('rmmod u_ether', read(self.calls))

    def test_its_hardware_addresses_are_its_own_or_it_does_not_start(self):
        good = MACS.split()[0]
        for bad in ('', good, good + ' ', '00:11:22:33:44:55 ' + good, '03:11:22:33:44:55 ' + good,
                    good + ' ' + good + ':66', good + ' 02:11:22:33:44:5g', good + '\n' + good):
            self.refused('failed', GRIMOIRE_USB_MAC=bad)
        self.assertNotIn('modprobe', read(self.calls))

    # ---- every end ----

    def test_down_is_safe_with_nothing_up_and_twice(self):
        for verb in ('down', 'stop-owned', 'down'):
            self.assertEqual(self.run_it(verb), {'state': 'off'})
        self.assertEqual(read(self.calls), '', 'with nothing up it runs no tool at all')
        self.plugged('usb1')
        self.assertEqual(self.run_it('stop-owned'), {'state': 'off'})
        self.as_it_was()
        self.assertEqual(self.run_it('stop-owned'), {'state': 'off'})
        self.as_it_was()

    def test_two_downs_at_once(self):
        self.plugged('usb1')
        both = [self.spawn('down'), self.spawn('stop-owned')]
        for p in both:
            self.assertEqual(p.communicate(timeout=25)[0], 'state=off\n')
        self.as_it_was()

    def test_two_ups_at_once_make_one(self):
        both = [self.spawn('up', '8090'), self.spawn('up', '8090')]
        for p in both:
            self.assertIn('state=up\n', p.communicate(timeout=25)[0])
        self.assertEqual(read(self.calls).count('modprobe usb_f_rndis'), 1)
        self.assertEqual(len(self.watchers()), 1)
        self.run_it('down')
        self.as_it_was()

    def test_another_port_or_another_grimoire_starts_afresh(self):
        self.plugged('usb1')
        self.assertEqual(self.run_it('up', '8091'), {'state': 'up', 'link': '0', 'lease': '0'})
        self.carrier('usb1', True)
        self.until('the new port', lambda: '-i usb1 -p tcp --dport 8091 -j ACCEPT' in self.firewall())
        self.assertNotIn('-i usb1 -p tcp --dport 8090 -j ACCEPT', self.firewall())
        self.assertEqual(len(self.watchers()), 1)
        self.run_it('down')
        self.as_it_was()

    def test_down_in_the_middle_of_up(self):
        for slow in ('modprobe', 'mkdir', 'ifconfig'):
            with self.subTest(slow=slow):
                mark = len(read(self.calls))
                up = self.spawn('up', '8090', FAKE_SLOW=slow)
                self.until('it is at ' + slow, lambda: slow in read(self.calls)[mark:])
                self.assertEqual(self.run_it('down'), {'state': 'off'})
                out = up.communicate(timeout=25)[0]
                self.assertIn('state=refused\nreason=stopped\n', out)
                self.as_it_was('at ' + slow)

    def test_quick_turns(self):
        for _ in range(4):
            up = self.spawn('up', '8090')
            down = self.spawn('down')
            up.communicate(timeout=25)
            down.communicate(timeout=25)
        self.assertEqual(self.run_it('up', '8090')['state'], 'up')
        self.run_it('down')
        self.as_it_was()

    def killed_at_each_step(self, verb):
        """The script killed (SIGKILL) at the Nth call of a tool, for every N it makes: what is left then is undone by
        the launcher's stop-owned."""
        n = 0
        while n < 200:
            n += 1
            count = os.path.join(self.state, 'count')
            if os.path.exists(count):
                os.unlink(count)
            if verb == 'up':
                killed = self.spawn('up', '8090', FAKE_KILL_AT=str(n))
                out = killed.communicate(timeout=25)[0]
                done = 'state=up' in out
            else:
                self.assertEqual(self.run_it('up', '8090')['state'], 'up')
                self.carrier('usb1', True)
                self.until('a server', lambda: self.run_it('status')['link'] == '1')
                # (the inner run that does the work, killed as "down" waits for it)
                killed = subprocess.Popen([self.shell, self.script, 'undo', '0'], stdout=subprocess.DEVNULL,
                                          env=dict(self.env, FAKE_KILL_AT=str(n)))
                done = killed.wait(timeout=25) >= 0
            self.assertEqual(self.run_it('stop-owned'), {'state': 'off'}, 'after a kill at call %d' % n)
            self.as_it_was('after a kill at call %d' % n)
            if done:
                break
        return n

    def test_up_killed_at_each_of_its_steps(self):
        self.assertGreater(self.killed_at_each_step('up'), 12)

    def test_down_killed_at_each_of_its_steps(self):
        self.assertGreater(self.killed_at_each_step('down'), 15)

    def test_a_tool_that_hangs_holds_nobody_up(self):
        up = self.spawn('up', '8090', FAKE_HANG='modprobe')
        self.until('it hangs', lambda: 'modprobe' in read(self.calls))
        began = time.monotonic()
        self.assertEqual(self.run_it('stop-owned'), {'state': 'off'})
        self.assertLess(time.monotonic() - began, 15)  # (what Grimoire gives a "down": usbnet.rs, limit)
        up.communicate(timeout=40)
        self.as_it_was()

    def test_a_server_that_does_not_listen_to_term(self):
        self.env['FAKE_UDHCPD_STUBBORN'] = '1'
        self.plugged('usb1')
        self.assertEqual(self.run_it('down'), {'state': 'off'})
        self.as_it_was()

    def test_a_server_whose_pid_was_not_kept_is_found_by_its_configuration(self):
        self.plugged('usb1')
        os.unlink(os.path.join(self.run_dir, 'grimoire-usbnet/dhcp'))
        self.assertEqual(self.run_it('down'), {'state': 'off'})
        self.as_it_was()

    def test_someone_elses_server_is_left_running(self):
        conf = os.path.join(self.tmp, 'theirs.conf')
        write(conf, 'lease_file %s/theirs\n' % self.tmp)
        theirs = subprocess.Popen(['udhcpd', '-f', conf], env=self.env, executable=os.path.join(self.tmp, 'bin/udhcpd'))
        try:
            self.plugged('usb1')
            # (its pid where this script keeps its own: the command line decides)
            write(os.path.join(self.run_dir, 'grimoire-usbnet/dhcp'), '%d\n' % theirs.pid)
            self.run_it('down')
            self.assertIsNone(theirs.poll())
        finally:
            theirs.kill()
            theirs.wait()
        self.as_it_was()

    def test_grimoire_killed(self):
        """The program that ran "up" is gone without a word: the watcher undoes it by itself, computer or none."""
        for computer in (False, True):
            app = subprocess.Popen(['/bin/sh', '-c', '"$0" "$1" up 8090; read -r forever', self.shell, self.script],
                                   env=self.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            self.assertEqual(app.stdout.readline(), 'state=up\n')
            self.until('it is up', lambda: self.run_it('status')['state'] == 'up')
            if computer:
                self.carrier('usb1', True)
                self.until('the link', lambda: self.run_it('status')['link'] == '1')
            app.kill()
            app.wait()
            app.stdin.close()
            app.stdout.close()
            self.until('the port is given back', lambda: self.run_it('status') == {'state': 'off', 'reason': 'gone'})
            self.until('the watcher ends', lambda: not self.watchers())
            os.unlink(os.path.join(self.run_dir, 'grimoire-usbnet.why'))
            self.as_it_was()

    def test_grimoire_gone_before_it_starts(self):
        gone = subprocess.Popen(['/usr/bin/true'])
        gone.wait()
        self.assertEqual(self.run_it('up', '8090', str(gone.pid)), {'state': 'refused', 'reason': 'gone'})
        self.assertNotIn('modprobe', read(self.calls))
        self.as_it_was()

    def test_a_watcher_another_took_over_from_ends_and_undoes_nothing(self):
        self.plugged('usb1')
        watch = os.path.join(self.run_dir, 'grimoire-usbnet/watch')
        first = read(watch)
        second = subprocess.Popen([self.shell, os.path.join(self.run_dir, 'grimoire-usbnet/usbnet.sh'), 'watch'],
                                  env=self.env, stdout=subprocess.DEVNULL)
        self.until('the second has it', lambda: read(watch) not in ('', first))
        self.until('the first ends', lambda: len(self.watchers()) == 1)
        self.assertTrue(os.path.exists(self.gadget('UDC')))
        self.run_it('down')
        second.wait(timeout=5)
        self.as_it_was()

    def test_the_watcher_holds_nothing_of_the_storage(self):
        self.run_it('up', '8090')
        self.assertEqual(len(self.watchers()), 1)
        self.assertIn(os.path.join(self.run_dir, 'grimoire-usbnet/usbnet.sh'), self.watchers()[0])

    def test_usage(self):
        for args in ((), ('nonsense',), ('up',), ('up', 'x'), ('up', '80901234'), ('up', '8090', '1x')):
            p = subprocess.run([self.shell, self.script, *args], env=self.env, stdout=subprocess.PIPE,
                               stderr=subprocess.PIPE, text=True)
            self.assertEqual((p.returncode, p.stdout), (2, ''), args)
            self.assertTrue(p.stderr.startswith('usage: usbnet.sh '), args)
        self.as_it_was()


# The Kindle's shell is busybox's ash, whose nearest relation here is dash; macOS's own sh is bash.
@unittest.skipUnless(shutil.which('dash') and os.path.realpath('/bin/sh') != os.path.realpath(shutil.which('dash') or ''),
                     'sh is dash already, or there is no dash')
class UsbNetInDash(UsbNet):
    shell = 'dash'


def main():
    """All of them at once, a few at a time: each has its own folder, and most of each is waiting."""
    if len(sys.argv) > 1:
        unittest.main()
    tests = [t for case in unittest.defaultTestLoader.loadTestsFromModule(sys.modules['__main__']) for t in case]

    def one(test):
        result = unittest.TestResult()
        test.run(result)
        return result

    with ThreadPoolExecutor(8) as pool:
        results = list(pool.map(one, tests))
    bad = [f for r in results for f in r.failures + r.errors]
    for test, text in bad:
        print('FAIL: %s\n%s' % (test.id(), text))
    print('usbnet.sh: %d checks, %d skipped, %d failed' % (len(tests), sum(len(r.skipped) for r in results), len(bad)))
    sys.exit(1 if bad or not tests else 0)


if __name__ == '__main__':
    main()
