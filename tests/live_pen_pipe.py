#!/usr/bin/env python3
# Live view's pen from pipes (LiveRawMap.pipe, issue #629): the headless app names a pipe for each pen
# viewer (GRIMOIRE_SIM_RAWPEN_PIPE), as a platform does whose system lets no app open the digitizer, and
# is held GRIMOIRE_SIM_STALL_MS after each read of the pens all the while. The writer here is such a
# platform's: every 4 ms a whole frame (every value the pen has) into each pipe that a viewer has open,
# never waiting; a pipe found full drops the frame, and the next one that fits comes after SYN_DROPPED.
# Checked, with two browsers watching: each has nearly every frame at once from its own pipe; a viewer
# that is stopped holds up neither the writer nor the other one, and goes on with whole frames after a
# break in the line; one that is killed leaves nobody to write to, and the next in its slot starts with
# what comes after it; the writer going and coming back, a sleep and a turn, and the app's end.
# Standard library only.
# usage: live_pen_pipe.py <port> <grimoire-headless> <out dir>
import errno, os, re, select, shutil, signal, socket, struct, subprocess, sys, threading, time, http.client

PORT, HEADLESS, OUT = int(sys.argv[1]), os.path.abspath(sys.argv[2]), os.path.abspath(sys.argv[3])
STALL_MS, FRAME_MS = 60, 4
HERE = os.path.dirname(os.path.abspath(__file__))
DOWN, GAP = 4, 8  # a sample's flags (live.rs)
fail = 0


def check(name, ok):
    global fail
    print(('ok   ' if ok else 'FAIL ') + name)
    if not ok:
        fail = 1


def post(path, form):
    c = http.client.HTTPConnection('127.0.0.1', PORT, timeout=10)
    c.request('POST', path, body=form.encode(), headers={'Content-Type': 'application/x-www-form-urlencoded'})
    r = c.getresponse()
    r.read()
    c.close()
    return dict(r.getheaders())


def mono_us():
    return time.clock_gettime_ns(time.CLOCK_MONOTONIC) // 1000


def p90(xs):
    xs = sorted(xs)
    return xs[int((len(xs) - 1) * 0.9)] if xs else None


EV = struct.Struct('=QQHHi')  # struct input_event in the host's layout (two unsigned longs, 64-bit)


def events(t_us, evs):
    return b''.join(EV.pack(t_us // 1_000_000, t_us % 1_000_000, t, c, v) for t, c, v in evs)


def whole(t_us, x, y, touch):
    # the tools, the touch and the buttons, the place, the pressure and the lean, then SYN_REPORT
    return events(t_us, [(1, 0x140, 1), (1, 0x141, 0), (1, 0x14a, touch), (1, 0x14b, 0), (1, 0x14c, 0),
                         (3, 0, x), (3, 1, y), (3, 0x18, 2000 if touch else 0), (3, 0x1a, 0), (3, 0x1b, 0), (0, 0, 0)])


class Pipe:
    # The writer's end of one viewer's pipe: opened only while somebody reads it.
    def __init__(self, path):
        self.path, self.fd, self.lost = path, None, True
        self.wrote, self.dropped, self.nobody, self.slowest = 0, 0, 0, 0.0

    def send(self, t_us, data):
        t0 = time.monotonic()
        self._send(t_us, data)
        self.slowest = max(self.slowest, time.monotonic() - t0)

    def _send(self, t_us, data):
        if self.fd is None:
            try:
                self.fd = os.open(self.path, os.O_WRONLY | os.O_NONBLOCK)
            except OSError as e:
                assert e.errno == errno.ENXIO, e
                self.nobody += 1
                return
            self.lost = True
        if self.lost:
            data = events(t_us, [(0, 3, 0), (0, 0, 0)]) + data
        try:
            n = os.write(self.fd, data)
            assert n == len(data), (n, len(data))  # (never half a frame)
            self.wrote, self.lost = self.wrote + 1, False
        except BlockingIOError:
            self.dropped, self.lost = self.dropped + 1, True
        except BrokenPipeError:
            self.close()
            self.nobody += 1

    def close(self):
        if self.fd is not None:
            os.close(self.fd)
        self.fd = None


class Browser:
    # GET /live/pen: its samples as they come, (arrival us, identity, x, y, state, flags), and its hellos.
    def __init__(self, session):
        self.s = socket.create_connection(('127.0.0.1', PORT), timeout=10)
        self.s.sendall(b'GET /live/pen HTTP/1.0\r\nCookie: %s\r\n\r\n' % session.encode())
        self.buf, self.got, self.hellos, self.open = b'', [], 0, True
        while b'\r\n\r\n' not in self.buf:
            self.buf += self.s.recv(4096)
        head, self.buf = self.buf.split(b'\r\n\r\n', 1)
        self.status = int(head.split()[1])
        self.t = threading.Thread(target=self.run, daemon=True)
        self.t.start()

    def run(self):
        while True:
            try:
                more = self.s.recv(65536)
            except OSError:
                more = b''
            if not more:
                self.open = False
                return
            now = mono_us()
            self.buf += more
            while len(self.buf) >= 5:
                n = struct.unpack('<I', self.buf[:4])[0]
                if len(self.buf) < 4 + n:
                    break
                kind, body, self.buf = self.buf[4], self.buf[5:4 + n], self.buf[4 + n:]
                if kind == 1:
                    self.hellos += 1
                if kind == 7:
                    for at in range(8, len(body), 20):
                        us, _, x, y, _, _, _, state, flags = struct.unpack('<IIHHHbbBB', body[at:at + 18])
                        self.got.append((now, us, x, y, state, flags))


def until(what, seconds=5.0):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if what():
            return True
        time.sleep(0.01)
    return False


d = OUT
shutil.rmtree(d, ignore_errors=True)
os.makedirs(os.path.join(d, 'root'))
shutil.copytree(os.path.join(HERE, 'fixtures', 'index'), os.path.join(d, 'root'), dirs_exist_ok=True)
with open(os.path.join(d, 'root', 'settings.ini'), 'a') as f:
    f.write('\nhttp_port=%d\n' % PORT)
script = open(os.path.join(HERE, 'scenarios', 'live_1_card.qs')).read().split('# live_check holds here')[0]
with open(os.path.join(d, 'card.qs'), 'w') as f:
    # (hold's paths are 63 bytes at most: from the app's own folder, which is d)
    f.write(script + 'hold sleep\nsleep\nhold wake\nwake\nhold turn\nrotate 1\nhold never\n')
fifo_main, stem = os.path.join(d, 'raw-main'), os.path.join(d, 'pen')
for p in (fifo_main, stem + '.0', stem + '.1'):
    os.mkfifo(p)
env = {k: v for k, v in os.environ.items() if not k.startswith('GRIMOIRE_')}
env.update(GRIMOIRE_ROOT=os.path.join(d, 'root'), GRIMOIRE_SCRIPT=os.path.join(d, 'card.qs'),
           GRIMOIRE_SHOTS=os.path.join(d, 'shots'), GRIMOIRE_LANG='en', GRIMOIRE_SIM_ADDRS='en0=127.0.0.1',
           GRIMOIRE_SIM_RAWPEN_MAIN=fifo_main, GRIMOIRE_SIM_RAWPEN_PIPE=stem, GRIMOIRE_SIM_STALL_MS=str(STALL_MS))
log = os.path.join(d, 'app.log')
app = subprocess.Popen([HEADLESS], cwd=d, env=env, stderr=open(log, 'w'), stdout=subprocess.DEVNULL)
pipes = [Pipe(stem + '.0'), Pipe(stem + '.1')]
sent, paused, stop, quiet_main = {}, threading.Event(), threading.Event(), threading.Event()


def feeder():
    # one long stroke, its place telling which frame it is; the main loop's own stand-in gets the same
    main = os.open(fifo_main, os.O_RDWR | os.O_NONBLOCK)
    i, start = 0, time.monotonic()
    while not stop.is_set():
        while time.monotonic() < start + i * FRAME_MS / 1000:
            time.sleep(0.0005)
        i += 1
        t, x, y = mono_us(), 100 + i % 1500, 200 + i // 1500
        data = whole(t, x, y, 0 if i < 5 else 1)
        try:
            if not quiet_main.is_set():
                os.write(main, data)
        except BlockingIOError:
            pass
        if paused.is_set():
            for p in pipes:
                p.close()
            continue
        sent[t & 0xFFFFFFFF] = (x, y)
        for p in pipes:
            p.send(t, data)
    for p in pipes:
        p.close()
    os.close(main)


def since(b, us):
    # b's samples of frames made at us or after (the test is far shorter than the identities' wrap)
    return [g for g in b.got if (g[1] - us) & 0xFFFFFFFF < 0x80000000]


def whole_ones(samples):
    # each is a frame that was written, at the place it was written with
    return all(sent.get(g[1]) == (g[2], g[3]) for g in samples)


def pids():
    return [int(p) for p in re.findall(r'live: \(simulator\) viewer pid (\d+)', open(log, errors='replace').read())]


def join():
    # a browser that watches the pen, and the process that serves it
    n = len(pids())
    b = Browser(session)
    until(lambda: len(pids()) > n)
    return b, (pids()[n:] or [None])[0]


def alive(pid):
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


try:
    if not until(lambda: re.search(r'live: \(simulator\) the code is (\d{6})', open(log, errors='replace').read()), 10):
        check('the card made a code', False)
        sys.exit(1)
    code = re.findall(r'live: \(simulator\) the code is (\d{6})', open(log, errors='replace').read())[-1]
    session = post('/live/pair', 'code=' + code).get('Set-Cookie', '').split(';')[0]
    feed = threading.Thread(target=feeder, daemon=True)
    feed.start()
    time.sleep(0.2)
    check('with no viewer nobody has a pipe open, and the writer writes to nobody',
          all(p.wrote == 0 and p.nobody > 0 for p in pipes))
    (one, pid_one), (two, pid_two) = join(), join()
    check('two pen streams answer, each from a process of its own', one.status == 200 and two.status == 200 and None not in (pid_one, pid_two))
    if None in (pid_one, pid_two):
        sys.exit(1)
    ok = until(lambda: one.got and two.got)
    t0 = mono_us()
    time.sleep(1.5)
    t1 = mono_us()
    n = len([us for us in sent if (us - t0) & 0xFFFFFFFF < (t1 - t0) - 100_000])
    for name, b in (('one', one), ('two', two)):
        got = [g for g in since(b, t0) if (g[1] - t0) & 0xFFFFFFFF < (t1 - t0) - 100_000]
        late = p90([(now - us & 0xFFFFFFFF) / 1000 for now, us, *_ in got])
        print('     browser %s: %d of %d frames, frame to browser p90 %.1f ms (main loop held %d ms a read)' % (name, len(got), n, late or -1, STALL_MS))
        check('browser %s has nearly every frame from a pipe of its own' % name, ok and len(got) >= 0.95 * n and whole_ones(got))
        check('and at once (p90 under half the hold)', late is not None and late < STALL_MS / 2)

    # One viewer stopped: its pipe fills.
    os.kill(pid_one, signal.SIGSTOP)
    full = until(lambda: any(p.dropped > 20 for p in pipes), 15)
    held = [p for p in pipes if p.dropped]
    t0 = mono_us()
    time.sleep(0.5)
    other = since(two, t0)
    late = p90([(now - us & 0xFFFFFFFF) / 1000 for now, us, *_ in other])
    check('a stopped viewer fills its own pipe alone, and whole frames are dropped', full and len(held) == 1)
    check('meanwhile the other has its samples at once (%d, p90 %.1f ms)' % (len(other), late or -1), len(other) > 50 and late is not None and late < STALL_MS / 2)
    t0 = mono_us()
    os.kill(pid_one, signal.SIGCONT)
    until(lambda: len(since(one, t0)) > 50)
    back = since(one, t0)
    first = next((g for g in one.got if g[5] & GAP and g[1] in sent and held and g is not one.got[0]), None)
    check('it goes on with what comes, every sample a whole frame', len(back) > 50 and whole_ones(one.got))
    check('and the line is broken where frames were dropped: the pen comes down anew there', first is not None and first[5] & DOWN != 0)
    check('the writer never waited (at most %.1f ms a frame)' % (max(p.slowest for p in pipes) * 1000), max(p.slowest for p in pipes) < 0.3)

    # One killed: nobody reads its pipe, and the next viewer in its slot starts with what comes then.
    os.kill(pid_one, signal.SIGKILL)
    gone = until(lambda: held[0].fd is None) if held else False
    t0 = mono_us()
    time.sleep(0.3)
    check('a killed viewer leaves nobody to write to; the other goes on', gone and held[0].fd is None and len(since(two, t0)) > 40)
    t0 = mono_us()
    three, _ = join()
    ok = until(lambda: len(since(three, t0)) > 50)
    check('the browser is let in again, in the same slot', three.status == 200 and ok and held[0].fd is not None)
    check('with nothing from before it came', len(since(three, t0)) == len(three.got) and whole_ones(three.got))

    # The writer goes and comes back.
    paused.set()
    time.sleep(0.3)
    counts = len(two.got), len(three.got)
    time.sleep(0.4)
    still = (len(two.got), len(three.got)) == counts and two.open and three.open
    paused.clear()
    t0 = mono_us()
    ok = until(lambda: len(since(two, t0)) > 50 and len(since(three, t0)) > 50)
    check('the writer gone, the viewers wait; back again, they go on', still and ok and whole_ones(two.got + three.got))

    # Asleep the pipes are closed, and the wake opens them again; a turn is a new hello and goes on.
    # (the app's script goes on only while the main loop's own stand-in is still)
    quiet_main.set()
    open(os.path.join(d, 'sleep'), 'w').close()
    slept = until(lambda: all(p.fd is None for p in pipes))
    time.sleep(0.2)
    counts = len(two.got), len(three.got)
    time.sleep(0.4)
    check('asleep nobody reads the pipes and nothing of the pen is sent', slept and (len(two.got), len(three.got)) == counts)
    for step in ('wake', 'turn'):
        hellos = two.hellos, three.hellos
        t0 = mono_us()
        open(os.path.join(d, step), 'w').close()
        ok = until(lambda: two.hellos > hellos[0] and three.hellos > hellos[1])
        t0 = mono_us()
        ok = ok and until(lambda: len(since(two, t0)) > 50 and len(since(three, t0)) > 50)
        check('right after a %s the samples come again' % step, ok and whole_ones(two.got + three.got))

    # The app's end: no viewer left, and nobody to write to.
    app.send_signal(signal.SIGTERM)
    app.wait(10)
    check('the app gone, no viewer is left and nobody has a pipe open',
          until(lambda: all(p.fd is None for p in pipes)) and until(lambda: not any(alive(p) for p in pids())))
finally:
    stop.set()
    if app.poll() is None:
        app.send_signal(signal.SIGTERM)
        try:
            app.wait(5)
        except subprocess.TimeoutExpired:
            app.kill()
sys.exit(fail)
