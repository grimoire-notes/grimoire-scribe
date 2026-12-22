// Live view: what Grimoire on the Kindle shows, as it shows it. src/live.c (rust/src/live.rs)
// streams the screen as PNG tiles over one long response (GET /live/stream); this draws them on a
// canvas and keeps it connected. The pen comes on a stream of its own (GET /live/pen): its samples
// draw a quick line on a canvas over the picture (fast ink), played out a few milliseconds behind
// the pen at the pace the Kindle read it (Playout), so a burst of samples draws as a smooth line
// and a gliding dot; the tiles' real ink replaces it as their batches say it reaches past it,
// while PNGs are still being decoded. Frames are little-endian: u32 length (of the type byte and
// the payload), u8 type, payload. 1 hello (u16 version 3, w, h, tile; u32 the screen's epoch, or
// on /live/pen the ink epoch), 2 tile (u16 x, y, w, h; the PNG), 3 batch end (u32 seq, u32 the
// Kindle's ms, u32 the newest pen sample's identity its ink holds, u32 that sample's ms, u32 the
// ink epoch it was presented in), 4 ping, 5 state (u8 0 awake, 1 asleep, 2 pairing, 3 bye, 4 paused while a
// password is typed on the Kindle; u8 1
// when Grimoire shows its colors inverted; u8 the front light's warmth, 0..24, 255 for none: the
// picture follows both unless the Invert switch or the Warmth slider here says otherwise), 6 pen
// (u16 x, y; u8 0 away, 1 hovering, 2 touching: drawn over the picture, never in it, while there
// is no /live/pen; a hello or any state but awake takes it away), 7 samples (u32 ink epoch, u32
// reset, then 20 bytes a sample, the first u32 its identity: the kernel's time of its frame in
// microseconds), 8 ink style (64 bytes), 9 layer (u8 0 the toolbar, 1 the clock and battery
// corner, 2 the toast; u8 0; u16 x, y, w, h; the PNG, none while it is not on the screen: drawn over
// the page in that order, the toolbar and the corner unless switched off here, the toast always, its
// PNG with alpha so that what shows under its round ends is what this page shows there; an id this
// page does not know is left out). src/live.h (live.rs's head) has them byte by byte. Under node
// (tests/live_check.js) it only exports the frame reader, the pure parts below and CodecRecorder
// (which the check runs on a stand-in encoder); tests/live_browser_check.js runs the page itself
// on DOM and canvas stand-ins.
(function () {
    'use strict';
    // The stream's frames from its chunks as they come: a frame may be cut anywhere. push gives the
    // frames the chunk completes, each {type, body} (body: the payload, its own bytes). The chunks
    // wait in a list (parts, the first read from at) and each body is copied once, when its frame is
    // whole: joining them at every chunk copied a big frame over and over.
    function Frames() {
        this.parts = [];
        this.at = 0;
        this.size = 0;  // (the bytes waiting)
    }
    // The bytes not read yet, joined (for the checks).
    Object.defineProperty(Frames.prototype, 'buf', {get() { return this.peek(this.size); }});
    // The next n waiting bytes, copied, without taking them.
    Frames.prototype.peek = function (n) {
        const out = new Uint8Array(n);
        for (let i = 0, got = 0, at = this.at; got < n; i++, at = 0) {
            const p = this.parts[i], k = Math.min(n - got, p.length - at);
            out.set(p.subarray(at, at + k), got);
            got += k;
        }
        return out;
    };
    // The next n waiting bytes, taken: a copy (a slice when they are all in one chunk).
    Frames.prototype.take = function (n) {
        if (!n) return new Uint8Array(0);
        const p = this.parts[0];
        const out = p.length - this.at >= n ? p.slice(this.at, this.at + n) : this.peek(n);
        this.size -= n;
        for (let left = n; left > 0;) {
            const q = this.parts[0], k = Math.min(left, q.length - this.at);
            left -= k;
            this.at += k;
            if (this.at === q.length) { this.parts.shift(); this.at = 0; }
        }
        return out;
    };
    Frames.prototype.push = function (chunk) {
        if (chunk.length) {
            this.parts.push(chunk);
            this.size += chunk.length;
        }
        const out = [];
        while (this.size >= 5) {
            const head = this.peek(5), len = head[0] | head[1] << 8 | head[2] << 16 | (head[3] << 24 >>> 0);
            if (len < 1 || len > 64 * 1024 * 1024) throw new Error('bad frame');
            if (this.size < 4 + len) break;
            this.take(5);
            out.push({type: head[4], body: this.take(len - 1)});
        }
        return out;
    };
    // The front light's color at a warmth (0..WARMEST, the Kindle's amber level): 6500 K at 0 (white:
    // the color is taken relative to it) to 2400 K at the warmest, in even steps of mireds (as the eye
    // sees them), from Tanner Helland's fit of the blackbody colors. [r, g, b], 0..255.
    const WARMEST = 24;
    function lightColor(level) {
        function rgb(kelvin) {
            const t = kelvin / 100;  // (at most 66 here: red is whole throughout)
            return [255, 99.4708025861 * Math.log(t) - 161.1195681661,
                t <= 19 ? 0 : 138.5177312231 * Math.log(t - 10) - 305.0447927307];
        }
        const w = Math.min(Math.max(level, 0), WARMEST) / WARMEST;
        const c = rgb(1e6 / (1e6 / 6500 + (1e6 / 2400 - 1e6 / 6500) * w)), white = rgb(6500);
        return c.map((v, i) => Math.round(Math.min(255, Math.max(0, v * 255 / white[i]))));
    }
    // The picture's look, the viewers' own (the Kindle's light is never told), kept on the Kindle
    // (GET and POST /live/look, settings.ini; this browser's localStorage too, all an older Grimoire
    // has): its warmth, a level 0..WARMEST or null to follow the front light's own ('follow' as
    // kept), and its brightness, a percent of the light, BRIGHT_MIN..100 in steps of BRIGHT_STEP.
    // Halfway and 90% where nothing is kept (#604, the owner: "change the default to 90 Brightness
    // and warmth at halfway"), and for a kept value it cannot read.
    const BRIGHT_MIN = 10, BRIGHT_STEP = 5, LOOK_WARMTH = 12, LOOK_BRIGHT = 90;
    function liveBrightness(v) {
        const n = Number(v);
        if (v === null || v === undefined || v === '' || !Number.isFinite(n)) return LOOK_BRIGHT;
        return Math.min(100, Math.max(BRIGHT_MIN, Math.round(n / BRIGHT_STEP) * BRIGHT_STEP));
    }
    function liveWarmth(v) {
        if (v === 'follow') return null;
        const n = Number(v);
        if (v === null || v === undefined || v === '' || typeof v === 'boolean' || !Number.isFinite(n)) return LOOK_WARMTH;
        return Math.min(WARMEST, Math.max(0, Math.round(n)));
    }
    // The light the picture is drawn in: the front light's color at a warmth, dimmed to a brightness
    // (a percent). The paper is in it, and the ink while inverted; black stays black.
    function pictureLight(level, bright) {
        return lightColor(level).map(v => Math.round(v * bright / 100));
    }
    // A pen frame's place: {x, y, state} (1 hovering, 2 touching), or null while the pen is away.
    function readPen(body) {
        if (body.length < 5 || !body[4]) return null;
        return {x: body[0] | body[1] << 8, y: body[2] | body[3] << 8, state: body[4]};
    }
    // The pen's mark in a canvas with k of its pixels to each of the screen's, the screen's corner at
    // (ox, oy), and u of its pixels to a unit (a CSS pixel on the page): a dot of the chosen color
    // (dot.color) and size (dot.size: DOT_SIZES), see-through while the pen hovers (alpha, the color's
    // opacity: the writing under it shows) and smaller and solid while it touches (less of the line it
    // draws hidden), inside a light edge and a dark one so it shows on paper, ink, mid gray, the warm
    // light and inverted alike. box: the whole pixels it covers, to take it away again. null without
    // a pen.
    const DOT_SIZES = {small: [4, 3], medium: [7, 5], large: [11, 8]};
    const DOT_COLORS = ['#f03c28', '#2f6fe4', '#1e9e4a', '#ff8a00', '#b02fd0'];
    const DOT = {color: DOT_COLORS[0], size: 'small'};
    const PEN_EDGE = 1, PEN_SEE = 0.55;
    function penMark(pen, k, u, ox = 0, oy = 0, dot = DOT) {
        if (!pen || !pen.state) return null;
        const hover = pen.state === 1, x = ox + (pen.x + 0.5) * k, y = oy + (pen.y + 0.5) * k;
        const radii = DOT_SIZES[dot.size] || DOT_SIZES.small;
        const r = (hover ? radii[0] : radii[1]) * u, edge = PEN_EDGE * u;
        const out = r + 2 * edge + 1;  // (1 more for the antialiased edge)
        const x0 = Math.floor(x - out), y0 = Math.floor(y - out);
        return {x, y, r, edge, alpha: hover ? PEN_SEE : 1, color: dot.color || DOT_COLORS[0],
                box: {x: x0, y: y0, w: Math.ceil(x + out) - x0, h: Math.ceil(y + out) - y0}};
    }
    // A dot color as the page remembers it: #rrggbb, else the first preset.
    function dotColor(v) { return /^#[0-9a-f]{6}$/i.test(String(v)) ? String(v).toLowerCase() : DOT_COLORS[0]; }
    function dotSize(v) { return Object.prototype.hasOwnProperty.call(DOT_SIZES, v) ? v : 'small'; }
    // The mark drawn: the dark edge outermost, the light one inside it, then the color. Only the color
    // is see-through while hovering: a faint edge would lose the dot on a page of its own shade. (Here
    // with the pure parts so tests/live_check.js can draw it on a stand-in context.)
    const PEN_LIGHT = 'rgba(255,255,255,0.9)', PEN_DARK = 'rgba(0,0,0,0.45)';
    function drawMark(ctx, m) {
        ctx.save();
        ctx.lineWidth = m.edge;
        ctx.strokeStyle = PEN_DARK;
        ctx.beginPath();
        ctx.arc(m.x, m.y, m.r + 1.5 * m.edge, 0, 2 * Math.PI);
        ctx.stroke();
        ctx.strokeStyle = PEN_LIGHT;
        ctx.beginPath();
        ctx.arc(m.x, m.y, m.r + 0.5 * m.edge, 0, 2 * Math.PI);
        ctx.stroke();
        ctx.globalAlpha = m.alpha;
        ctx.fillStyle = m.color || DOT_COLORS[0];
        ctx.beginPath();
        ctx.arc(m.x, m.y, m.r, 0, 2 * Math.PI);
        ctx.fill();
        ctx.restore();
    }
    // Where a w x h picture goes in a fw x fh film: whole, centered, scale k. A recording keeps the
    // size it started with (an MP4's track cannot change it: Chrome's frames after a turn came out
    // corrupt), so the turned screen goes in it smaller.
    function filmFit(w, h, fw, fh) {
        if (w === fw && h === fh) return {k: 1, x: 0, y: 0};
        const k = Math.min(fw / w, fh / h);
        return {k, x: Math.floor((fw - w * k) / 2), y: Math.floor((fh - h * k) / 2)};
    }
    // Record's format: an MP4 wherever the browser can make one, Transparent paper too (an MP4 has
    // no transparency, so the paper is drawn in). supported(type) is MediaRecorder.isTypeSupported;
    // h264, what probeH264 found VideoEncoder takes (filmChoices' first that it supports: {codec,
    // width, height, format, hw}), null for none. First MediaRecorder's own MP4 (Chrome, Safari: via
    // 'recorder'), else the page's own (via 'codecs': Firefox's MediaRecorder writes only WebM and
    // Ogg, but its VideoEncoder makes H.264, which CodecRecorder puts in an MP4), and WebM only where
    // neither can (why 'browser'). A browser that names none records its own choice, which nothing
    // here can name.
    const MP4 = ['video/mp4;codecs=avc1.42E01E', 'video/mp4;codecs=avc1', 'video/mp4'];
    const WEBM = ['video/webm;codecs=vp8', 'video/webm;codecs=vp9', 'video/webm'];
    function recordType(supported, h264) {
        const first = list => list.find(t => { try { return !!supported(t); } catch (e) { return false; } });
        const mp4 = first(MP4), webm = first(WEBM);
        if (mp4) return {mime: mp4, ext: 'mp4', why: '', via: 'recorder'};
        if (h264) return {mime: 'video/mp4', ext: 'mp4', why: '', via: 'codecs', codec: h264.codec, film: h264};
        if (webm) return {mime: webm, ext: 'webm', why: 'browser', via: 'recorder'};
        return {mime: '', ext: '', why: '', via: 'recorder'};  // (the file named by the type the recorder says it made)
    }
    // The H.264 asked of VideoEncoder: Baseline only, which has no B frames, so the frames come in
    // the order they show and mp4Boxes needs no reordering table. Constrained Baseline first (what
    // hardware encoders and Firefox's take), plain Baseline next, at levels 5.1, 5.0 (enough for
    // both Scribes' screens: 1986 x 2648 is 20,750 macroblocks) and 4.2 and 3.1 for a smaller film.
    const H264 = ['avc1.42E033', 'avc1.420033', 'avc1.42E032', 'avc1.42E02A', 'avc1.42001f'];
    const FILM_FPS = 15, FILM_BITRATE = 4e6;
    function filmConfig(codec, width, height, format = 'avc', hw = '') {
        const c = {codec, width, height, bitrate: FILM_BITRATE, framerate: FILM_FPS, avc: {format}};
        if (hw) c.hardwareAcceleration = hw;
        return c;
    }
    // What probeH264 asks VideoEncoder, in order, for a w x h screen: the screen's own size, then
    // smaller ones (a hardware encoder may take no side over 2304, or 1920: Firefox's refused the
    // Scribe's 2480 px), each with the length-prefixed form (description: avcC) and Annex B (start
    // codes, the parameter sets in the stream: annexbSample makes the MP4's samples of it), and the
    // browser's own choice of hardware before asking for software or hardware outright. Sizes are
    // even (4:2:0).
    function filmChoices(w, h) {
        const even = v => Math.max(2, 2 * Math.round(v / 2));
        const sizes = [];
        for (const box of [Infinity, 2304, 1920, 1280]) {
            const k = Math.min(1, box / Math.max(w, h));
            const s = {width: even(w * k), height: even(h * k)};
            if (!sizes.some(t => t.width === s.width && t.height === s.height)) sizes.push(s);
        }
        const out = [];
        for (const size of sizes)
            for (const hw of ['', 'prefer-software', 'prefer-hardware'])
                for (const format of ['avc', 'annexb'])
                    for (const codec of H264) out.push({codec, width: size.width, height: size.height, format, hw});
        return out;
    }
    // Annex B's NAL units (after each 00 00 01 or 00 00 00 01) as views of data.
    function annexbNals(data) {
        const out = [];
        let start = -1;
        for (let i = 0; i + 2 < data.length; i++) {
            if (data[i] === 0 && data[i + 1] === 0 && data[i + 2] === 1) {
                if (start >= 0) {
                    let end = i;
                    while (end > start && data[end - 1] === 0) end--;  // (the 4-byte code's leading zero)
                    out.push(data.subarray(start, end));
                }
                start = i + 3;
                i += 2;
            }
        }
        if (start >= 0 && start < data.length) out.push(data.subarray(start));
        return out;
    }
    // An Annex B chunk as an MP4 sample: its pictures' NAL units, each after its length (4 bytes, big
    // endian); the parameter sets (7, 8: kept for avcC) and access unit delimiters (9) left out.
    // sps and pps: the parameter sets it carried, if any.
    function annexbSample(data) {
        const nals = annexbNals(data), keep = [];
        let sps = null, pps = null, n = 0;
        for (const nal of nals) {
            const type = nal[0] & 31;
            if (type === 7) sps = sps || nal;
            else if (type === 8) pps = pps || nal;
            else if (type !== 9) { keep.push(nal); n += 4 + nal.length; }
        }
        const out = new Uint8Array(n);
        let at = 0;
        for (const nal of keep) {
            out[at] = nal.length >>> 24; out[at + 1] = (nal.length >>> 16) & 255;
            out[at + 2] = (nal.length >>> 8) & 255; out[at + 3] = nal.length & 255;
            out.set(nal, at + 4);
            at += 4 + nal.length;
        }
        return {sample: out, sps, pps};
    }
    // The avcC box's body of one SPS and one PPS (Baseline: no extension fields).
    function avcCOf(sps, pps) {
        const out = new Uint8Array(11 + sps.length + pps.length);
        out.set([1, sps[1], sps[2], sps[3], 0xFF, 0xE1, sps.length >> 8, sps.length & 255]);
        out.set(sps, 8);
        out.set([1, pps.length >> 8, pps.length & 255], 8 + sps.length);
        out.set(pps, 11 + sps.length);
        return out;
    }
    // An MP4 of one H.264 track from WebCodecs' chunks, as its boxes: {ftyp, mdat (its header),
    // moov}; the file is ftyp, mdat, every sample's bytes in order, then moov, which says where each
    // one is (each sample its own chunk). samples: [{size, ts (us), key}] in the order they came;
    // avcC: the decoder config's description (the SPS and PPS); endUs: when the last one stops
    // showing. A frame comes only when the picture changed, each lasting until the next (a still
    // screen is one long frame). Past 4 GB the offsets and mdat's size take 64 bits.
    const MP4_SCALE = 30000;  // the track's ticks a second (its u32 duration holds 39 hours of them)
    function mp4Boxes(samples, avcC, width, height, endUs) {
        function be(n, size) {
            const b = new Uint8Array(size);
            for (let i = size - 1; i >= 0 && n > 0; i--, n = Math.floor(n / 256)) b[i] = n % 256;
            return b;
        }
        function cat(parts) {
            let n = 0;
            for (const p of parts) n += p.length;
            const out = new Uint8Array(n);
            for (let i = 0, at = 0; i < parts.length; at += parts[i].length, i++) out.set(parts[i], at);
            return out;
        }
        const text = s => Uint8Array.from(s, c => c.charCodeAt(0));
        const box = (type, ...parts) => { const body = cat(parts); return cat([be(body.length + 8, 4), text(type), body]); };
        const full = (type, version, flags, ...parts) => box(type, be(version, 1), be(flags, 3), ...parts);
        function table(values, size) {
            const out = new Uint8Array(values.length * size), d = new DataView(out.buffer);
            values.forEach((v, i) => {
                if (size === 8) d.setUint32(i * 8, Math.floor(v / 4294967296));
                d.setUint32(i * size + size - 4, v % 4294967296);
            });
            return out;
        }
        const ticks = us => Math.round(us * MP4_SCALE / 1e6);
        const n = samples.length, deltas = [], stts = [], keys = [], offsets = [];
        for (let i = 0; i < n; i++) {
            const next = i + 1 < n ? samples[i + 1].ts : endUs;
            const d = Math.max(1, ticks(next) - ticks(samples[i].ts));
            deltas.push(d);
            if (stts.length && stts[stts.length - 1][1] === d) stts[stts.length - 1][0]++;
            else stts.push([1, d]);
            if (samples[i].key) keys.push(i + 1);
        }
        const ftyp = box('ftyp', text('isom'), be(512, 4), text('isomiso2avc1mp41'));
        let bytes = 0;
        for (const s of samples) bytes += s.size;
        const mdat = bytes + 8 > 0xFFFFFFFF ? cat([be(1, 4), text('mdat'), be(bytes + 16, 8)])
                                            : cat([be(bytes + 8, 4), text('mdat')]);
        let at = ftyp.length + mdat.length;
        for (const s of samples) {
            offsets.push(at);
            at += s.size;
        }
        const dur = deltas.reduce((a, b) => a + b, 0), movie = Math.round(dur * 1000 / MP4_SCALE);
        const matrix = table([0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000], 4);
        const avc1 = box('avc1', be(0, 6), be(1, 2), be(0, 16), be(width, 2), be(height, 2),
            be(0x480000, 4), be(0x480000, 4), be(0, 4), be(1, 2), be(0, 32), be(0x18, 2), be(0xFFFF, 2),
            box('avcC', avcC));
        const stbl = box('stbl',
            full('stsd', 0, 0, be(1, 4), avc1),
            full('stts', 0, 0, be(stts.length, 4), table([].concat(...stts), 4)),
            full('stss', 0, 0, be(keys.length, 4), table(keys, 4)),
            full('stsc', 0, 0, be(1, 4), be(1, 4), be(1, 4), be(1, 4)),
            full('stsz', 0, 0, be(0, 4), be(n, 4), table(samples.map(s => s.size), 4)),
            at > 0xFFFFFFFF ? full('co64', 0, 0, be(n, 4), table(offsets, 8))
                            : full('stco', 0, 0, be(n, 4), table(offsets, 4)));
        const moov = box('moov',
            full('mvhd', 0, 0, be(0, 8), be(1000, 4), be(movie, 4), be(0x10000, 4), be(0x100, 2), be(0, 10),
                matrix, be(0, 24), be(2, 4)),
            box('trak',
                full('tkhd', 0, 3, be(0, 8), be(1, 4), be(0, 4), be(movie, 4), be(0, 16), matrix,
                    be(width * 65536, 4), be(height * 65536, 4)),
                box('mdia',
                    full('mdhd', 0, 0, be(0, 8), be(MP4_SCALE, 4), be(dur, 4), be(0x55C4, 2), be(0, 2)),  // ('und')
                    full('hdlr', 0, 0, be(0, 4), text('vide'), be(0, 12), text('VideoHandler\0')),
                    box('minf',
                        full('vmhd', 0, 1, be(0, 8)),
                        box('dinf', full('dref', 0, 0, be(1, 4), full('url ', 0, 1))),
                        stbl))));
        return {ftyp, mdat, moov};
    }
    // Record's MP4 where MediaRecorder writes none (recordType's 'codecs'): canvas's frames encoded
    // as H.264 by WebCodecs and put in an MP4 by mp4Boxes. frame() says the canvas changed: the frame
    // is taken once the code that changed it has run to its end (the pen's mark is drawn away and
    // back in two steps), in a microtask rather than at an animation frame, so a recording goes on
    // while the tab is hidden; at most FILM_FPS a second (one asked sooner waits on a timer), a key
    // frame when 2 s have passed since the last, so the file seeks. stop() takes the picture still
    // waiting, finishes the encoding and gives done the MP4 as a Blob, or null when nothing came
    // (the encoder refused the size, or failed before its first frame).
    function CodecRecorder(canvas, codec, done, choice) {
        this.canvas = canvas;
        this.width = canvas.width;
        this.height = canvas.height;
        this.format = (choice && choice.format) || 'avc';
        this.done = done;
        this.samples = [];  // {size, ts, key}
        this.datas = [];    // their bytes
        this.avcC = null;
        this.t0 = -1;       // performance.now() at the first frame, whose timestamp is 0
        this.last = -Infinity;    // performance.now() at the last frame taken
        this.lastTs = -Infinity;  // and its timestamp
        this.lastKey = -Infinity;
        this.soon = false;
        this.timer = 0;
        this.stopped = false;
        this.encoder = new VideoEncoder({
            output: (chunk, meta) => this.took(chunk, meta),
            error: () => this.stop(),  // (what came before it is kept)
        });
        this.encoder.configure(filmConfig(codec, this.width, this.height, this.format, (choice && choice.hw) || ''));
    }
    CodecRecorder.prototype.frame = function () {
        if (this.stopped || this.soon) return;
        const wait = this.last + 1000 / FILM_FPS - performance.now();
        if (wait > 0) {
            if (!this.timer) this.timer = setTimeout(() => { this.timer = 0; this.frame(); }, wait);
            return;
        }
        this.soon = true;
        queueMicrotask(() => {
            if (!this.soon) return;  // (taken already, by stop)
            this.soon = false;
            this.take();
        });
    };
    CodecRecorder.prototype.take = function () {
        if (this.timer) {
            clearTimeout(this.timer);
            this.timer = 0;
        }
        if (this.encoder.state !== 'configured') return;
        if (this.encoder.encodeQueueSize > 3 && !this.stopped) {  // (behind: this picture once it caught up)
            this.timer = setTimeout(() => { this.timer = 0; this.frame(); }, 1000 / FILM_FPS);
            return;
        }
        const now = performance.now();
        if (this.t0 < 0) this.t0 = now;
        // (Stop's picture may come sooner than 1/15 s after the last: it takes the next slot.)
        const ts = Math.max(Math.round((now - this.t0) * 1000), this.lastTs + Math.round(1e6 / FILM_FPS));
        const key = ts - this.lastKey >= 2e6;
        let frame = null;
        try {
            frame = new VideoFrame(this.canvas, {timestamp: ts});
            this.encoder.encode(frame, {keyFrame: key});
            this.last = now;
            this.lastTs = ts;
            if (key) this.lastKey = ts;
        } catch (e) { /* this picture is lost; the next change brings another */ }
        if (frame) frame.close();
    };
    CodecRecorder.prototype.took = function (chunk, meta) {
        const d = meta && meta.decoderConfig && meta.decoderConfig.description;
        if (d && !this.avcC)
            this.avcC = new Uint8Array(ArrayBuffer.isView(d) ? d.buffer.slice(d.byteOffset, d.byteOffset + d.byteLength) : d.slice(0));
        let data = new Uint8Array(chunk.byteLength);
        chunk.copyTo(data);
        if (this.format === 'annexb' || (!d && !this.avcC && data.length > 3 && data[0] === 0 && data[1] === 0 &&
                                         (data[2] === 1 || (data[2] === 0 && data[3] === 1)))) {
            // Annex B (asked for, or what came without a description): the parameter sets go to avcC.
            const b = annexbSample(data);
            if (b.sps && b.pps && !this.avcC) this.avcC = avcCOf(b.sps, b.pps);
            data = b.sample;
        }
        this.datas.push(data);
        this.samples.push({size: data.length, ts: chunk.timestamp, key: chunk.type === 'key'});
    };
    CodecRecorder.prototype.stop = function () {
        if (this.stopped) return;
        this.stopped = true;
        if (this.timer || this.soon) {  // (the last change, still waiting for its turn)
            this.soon = false;
            this.take();
        }
        const end = performance.now();
        const finish = () => {
            try { this.encoder.close(); } catch (e) { /* closed already, by its error */ }
            let blob = null;
            const n = this.samples.length;
            if (n && this.avcC) {
                // The last picture shows until Stop, and for a frame's time at least.
                const endUs = Math.max(Math.round((end - this.t0) * 1000), this.samples[n - 1].ts + Math.round(1e6 / FILM_FPS));
                const b = mp4Boxes(this.samples, this.avcC, this.width, this.height, endUs);
                blob = new Blob([b.ftyp, b.mdat].concat(this.datas, [b.moov]), {type: 'video/mp4'});
            }
            this.samples = [];
            this.datas = [];
            this.done(blob);
        };
        if (this.encoder.state === 'configured') this.encoder.flush().then(finish, finish);
        else finish();
    };
    // Fast ink has a separate transport and canvas. Identities, not clock comparisons, reconcile it:
    // each sample's is the kernel's time of its frame in microseconds, which the tiles' watermark
    // names too, and they wrap (u32).
    const after = (a, b) => ((a - b) | 0) > 0;
    const QUIET_MS = 10 * 60 * 1000;
    // The ms stamp shares the kernel frame's time but wraps only every 49 days. It resolves
    // old tile watermarks across long gaps; nearby raw/scaled frames still use their exact ids.
    const sampleAfter = (a, aMs, b, bMs) => {
        if (aMs !== undefined && bMs !== undefined) {
            const elapsed = (aMs - bMs) | 0;
            if (Math.abs(elapsed) > QUIET_MS) return elapsed > 0;
        }
        return after(a, b);
    };
    function readStyle(body) {
        if (body.length !== 64) throw new Error('bad ink style');
        const d = new DataView(body.buffer, body.byteOffset, body.length);
        const f = i => d.getFloat32(i, true), r = i => Array.from({length: 4}, (_, k) => d.getInt32(i + k * 4, true));
        return {enabled: !!body[0], tool: body[1], white: !!body[2], whole: !!body[3],
            min: f(4), max: f(8), floor: f(12), ceiling: f(16), gamma: f(20),
            opacityMin: f(24), opacityMax: f(28), clip: r(32), exclude: r(48)};
    }
    function readSamples(body) {
        if (body.length < 8 || (body.length - 8) % 20) throw new Error('bad pen samples');
        const d = new DataView(body.buffer, body.byteOffset, body.length), samples = [];
        for (let at = 8; at < body.length; at += 20) samples.push({
            id: d.getUint32(at, true), ms: d.getUint32(at + 4, true),
            x: d.getUint16(at + 8, true), y: d.getUint16(at + 10, true), pressure: d.getUint16(at + 12, true) / 65535,
            tiltX: d.getInt8(at + 14), tiltY: d.getInt8(at + 15), state: body[at + 16], flags: body[at + 17]});
        return {epoch: d.getUint32(0, true), reset: !!d.getUint32(4, true), samples};
    }
    const inside = (r, s) => s.x >= r[0] && s.y >= r[1] && s.x < r[0] + r[2] && s.y < r[1] + r[3];
    function inkWidth(style, s) {
        const range = style.ceiling - style.floor;
        const p = Math.pow(Math.min(1, Math.max(0, (s.pressure - style.floor) / Math.max(.0001, range))), style.gamma);
        return {width: Math.max(.1, style.min + (style.max - style.min) * p),
            opacity: Math.min(1, Math.max(0, style.opacityMin + (style.opacityMax - style.opacityMin) * p))};
    }
    // The samples' times on one line (ms, a float): the identities' microseconds unwrapped from the
    // first one after a reset. Several frames in one millisecond keep their order and spacing.
    function Timeline() { this.reset(); }
    Timeline.prototype.reset = function () { this.last = null; this.at = 0; };
    Timeline.prototype.time = function (id) {
        if (this.last === null) { this.last = id >>> 0; this.at = 0; return 0; }
        const d = ((id - this.last) | 0) / 1000;
        if (d > 0) { this.last = id >>> 0; this.at += d; return this.at; }
        return this.at + d;  // (an older one, or the same frame again: where it falls)
    };
    function FastInk() { this.line = new Timeline(); this.reset(); }
    // (The timeline goes on: identities are the Kindle's clock across strokes and epochs alike.)
    FastInk.prototype.reset = function () {
        this.segments = []; this.prev = null; this.active = false; this.id = 0; this.ack = 0; this.ackMs = undefined; this.pen = null;
        this.trail = [];
        // (guess: since: from when the samples are of one stroke, or one hover; guessed: the ink guessed for the
        // draw at guessedFor; miss: by how much it was off of late, px, at missAt)
        this.since = 0; this.guessed = null; this.guessedFor = 0; this.miss = 0; this.missAt = -Infinity;
    };
    // A sample in (false for one older than the last: a stream never goes back). t: its time on the
    // timeline. A gap (LIVE_GAP) breaks the stroke; only a pen-down (LIVE_DOWN) starts one.
    FastInk.prototype.accept = function (sample, style) {
        if (this.id && after(this.id, sample.id)) return false;
        sample.t = this.line.time(sample.id);
        if (sample.flags & 8) { this.prev = null; this.active = false; }
        this.id = sample.id;
        this.takenAt = this.heardAt;
        this.pen = sample.state ? sample : null;
        const last = this.trail[this.trail.length - 1];
        if (!last || last.state !== sample.state || (sample.flags & 12)) this.since = sample.t;
        this.trail.push(sample);
        if (this.trail.length > 512) this.trail.splice(0, this.trail.length - 512);
        if (sample.flags & 4) {
            this.active = !!(style && style.enabled && !style.whole && (sample.flags & 16) &&
                inside(style.clip, sample) && !inside(style.exclude, sample));
            this.prev = null;
        }
        if (sample.state !== 2 || !(sample.flags & 16) || !style || !style.enabled) {
            this.active = false; this.prev = null; return true;
        }
        if (this.active) {
            const to = Object.assign({}, sample, inkWidth(style, sample));
            if (!this.ack || sampleAfter(sample.id, sample.ms, this.ack, this.ackMs)) {
                this.segments.push({from: this.prev || to, to, style});
                // A stalled tile transport cannot grow this canvas's history without bound.
                if (this.segments.length > 2048) this.segments.shift();
            }
            this.prev = to;
        }
        return true;
    };
    // Start a fresh timeline after silence, including when this computer's clock paused during
    // sleep or old and new samples arrive in one burst. Only actual, matching samples call heard:
    // an empty reset or a packet from another epoch cannot consume the recovery before the pen.
    FastInk.prototype.heard = function (now, ms) {
        const quiet = (this.heardAt !== undefined && now - this.heardAt > QUIET_MS) ||
            (this.heardMs !== undefined && ((ms - this.heardMs) | 0) > QUIET_MS);
        this.heardAt = now;
        this.heardMs = ms;
        if (quiet) {
            this.reset();
            this.line.reset();
        }
        return quiet;
    };
    FastInk.prototype.reconcile = function (id, ms) {
        if (!id || (this.ack && !sampleAfter(id, ms, this.ack, this.ackMs))) return;
        this.ack = id;
        this.ackMs = ms;
        this.segments = this.segments.filter(s => sampleAfter(s.to.id, s.to.ms, id, ms));
        // Keep prev: the next segment must still start where the now-authoritative ink ended.
    };
    // Where the pen is at time t of the timeline: between the samples on either side of it, where both
    // say the same (hovering, or touching) and are close in time (a glide, not a jump across a gap or
    // a lift); else the last one before it. null while away, or before the first sample.
    FastInk.prototype.penAt = function (t) {
        const tr = this.trail;
        let i = tr.length - 1;
        while (i >= 0 && tr[i].t > t) i--;
        if (i < 0) return null;
        const a = tr[i], b = tr[i + 1];
        if (!a.state) return null;
        if (!b || b.state !== a.state || (b.flags & 12) || b.t - a.t > 60 || b.t <= a.t) return {x: a.x, y: a.y, state: a.state};
        const f = (t - a.t) / (b.t - a.t);
        return {x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f, state: a.state};
    };
    // The box the quick ink covers as far as until, in a canvas with k of its pixels to each of the
    // screen's ({x, y, w, h}, whole pixels, a pixel more each side for the antialiasing), or null.
    FastInk.prototype.box = function (k, until) {
        let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
        for (const seg of this.shown(until)) {
            const s = played(seg, until);
            if (!s) continue;
            const r = Math.max(s.from.width, s.to.width) / 2;
            x0 = Math.min(x0, s.from.x - r, s.to.x - r); y0 = Math.min(y0, s.from.y - r, s.to.y - r);
            x1 = Math.max(x1, s.from.x + r, s.to.x + r); y1 = Math.max(y1, s.from.y + r, s.to.y + r);
        }
        if (x1 < x0) return null;
        const bx = Math.floor(x0 * k) - 2, by = Math.floor(y0 * k) - 2;
        return {x: bx, y: by, w: Math.ceil(x1 * k) + 2 - bx, h: Math.ceil(y1 * k) + 2 - by};
    };
    // Whether anything is still to play after time t (another animation frame is wanted).
    FastInk.prototype.pending = function (t) {
        return this.trail.length > 0 && this.trail[this.trail.length - 1].t > t;
    };
    // The guess (#635). Where a draw's time is past the newest sample's (the playout's clock runs up to its reach
    // ahead) the pen's way on from there is guessed, for that draw alone: ink joined to the line's end, laid as
    // the stroke's own, and the dot at its end. The next draw guesses again from what has come since, and no
    // draw of another time has it (shown), so no part of it is ever kept, by the page or in a recording. Ink is
    // guessed only on from quick ink that shows, which ends at the pen: none with the pen up, over lost samples,
    // in white (the eraser's too), or where the tiles have the line's end already (a see-through pen's would be
    // darker where the two join).
    // Place, speed and acceleration come from the stroke's samples of the last GUESS_KEEP ms by least squares.
    // An older one counts less, by how far a hand's change of acceleration can have taken it, and the
    // acceleration is held towards nothing, both by the pace of this very stretch: slow writing gets a calm
    // fit, quick writing a lively one. It is cut short before a turn or a stop (GUESS_TURN), before a lift the
    // falling pressure tells of (GUESS_FALL), and while its own guesses of just now fell wide (GUESS_MISS).
    // Samples that waited and were stamped only as they were read lie in a bunch, microseconds apart, and tell of a
    // speed no pen has: there is no guess from a stretch with more of them than one a ms (a tablet reads one in 2 ms
    // at most), and none is longer than the pen's pace over the whole stretch allows a hand (GUESS_LIVELY).
    const GUESS_KEEP = 30;     // (ms: how long a hand keeps an acceleration, 5 strokes up and 5 down a second)
    const GUESS_LIVELY = 1.5;  // (a hand's top speed over its mean speed)
    const GUESS_NOISE = 0.8;   // (px: a sample's error, its rounding to whole pixels in it)
    const GUESS_TURN = 0.3;    // (rad, or share of the speed: no further than the pen turns or slows by that)
    const GUESS_FALL = 0.5;    // (of the time the falling pressure has left)
    const GUESS_MISS = 2, GUESS_LOOK = 8, GUESS_MEMORY = 150;  // (px off, LOOK ms ahead: from there on shorter; remembered ms)
    const GUESS_SILENT = 100;  // (ms without a sample newer than the last: no guess)
    const swing = h => GUESS_KEEP * GUESS_KEEP * (Math.exp(-h / GUESS_KEEP) - 1 + h / GUESS_KEEP);  // (h^2/2, dying away)
    // From the sample tr[n], want ms on: {h: as far as it goes, at(ms): [x, y]}, or null. free: without the cuts.
    function guessFrom(tr, n, since, want, free) {
        const s = tr[n];
        let i = n, far = GUESS_NOISE;
        while (i > 0 && tr[i - 1].t >= since && s.t - tr[i - 1].t <= GUESS_KEEP) i--;
        if (n - i < 2 || s.t - tr[i].t < n - i) return null;
        for (let k = i; k < n; k++) far = Math.max(far, Math.hypot(tr[k].x - s.x, tr[k].y - s.y));
        const pull = GUESS_LIVELY * far / Math.max(8, s.t - tr[i].t) / GUESS_KEEP, drift = pull / GUESS_KEEP / 6 / GUESS_NOISE;
        let a = 0, b = 0, c = 0, d = 0, e = 0, f = (GUESS_NOISE / pull) ** 2, x0 = 0, x1 = 0, x2 = 0, y0 = 0, y1 = 0, y2 = 0;
        for (let k = n; k >= i; k--) {
            const u = tr[k].t - s.t, g = drift * u * u * u, w = 1 / (1 + g * g), h = u * u / 2;
            const x = (tr[k].x - s.x) * w, y = (tr[k].y - s.y) * w;
            a += w; b += w * u; c += w * h; d += w * u * u; e += w * u * h; f += w * h * h;
            x0 += x; x1 += x * u; x2 += x * h; y0 += y; y1 += y * u; y2 += y * h;
        }
        const A = d * f - e * e, B = c * e - b * f, D = b * e - c * d, E = a * f - c * c, F = b * c - a * e, G = a * d - b * b;
        const det = a * A + b * B + c * D;
        const of = (p, q, r) => [(A * p + B * q + D * r) / det, (B * p + E * q + F * r) / det, (D * p + F * q + G * r) / det];
        const X = of(x0, x1, x2), Y = of(y0, y1, y2);
        const at = u => { const g = swing(u); return [s.x + X[0] + X[1] * u + X[2] * g, s.y + Y[0] + Y[1] * u + Y[2] * g]; };
        let h = Math.min(want, s.t - since);
        if (!free) {
            const speed = Math.hypot(X[1], Y[1]), pulled = Math.hypot(X[2], Y[2]);
            if (pulled > 0) h = Math.min(h, GUESS_TURN * speed / pulled);
            let k = n;
            while (k > i && s.t - tr[k].t < 8) k--;
            const fall = (tr[k].pressure - s.pressure) / (s.t - tr[k].t);
            if (fall > 0) h = Math.min(h, GUESS_FALL * s.pressure / fall);
            const [x, y] = at(h), way = Math.hypot(x - s.x, y - s.y), most = GUESS_LIVELY * far / (s.t - tr[i].t) * h;
            if (way > most) h *= most / way;
        }
        if (!(h > 0) || !Number.isFinite(X[0] + X[1] + X[2] + Y[0] + Y[1] + Y[2])) return null;
        return {h, at};
    }
    // The guess for the draw at time until (undefined: a draw with none): {x, y, state} of its end, or null; its
    // ink is kept in guessed for box and draw at that same time.
    FastInk.prototype.guess = function (until, now) {
        this.guessed = null;
        const tr = this.trail, n = tr.length - 1, s = tr[n];
        if (until === undefined || !s || !s.state || !(until > s.t) || until === Infinity || now - this.takenAt >= GUESS_SILENT) return null;
        const g = guessFrom(tr, n, this.since, until - s.t, false);
        if (!g) return null;
        if (s.t > this.missAt) {  // (what it would have said LOOK ms ago of where the pen is now)
            let k = n;
            while (k > 0 && s.t - tr[k].t < GUESS_LOOK - 0.5) k--;
            const old = tr[k].t - this.since >= GUESS_LOOK - 1 ? guessFrom(tr, k, this.since, s.t - tr[k].t, true) : null;
            const p = old && old.at(old.h);
            this.miss = Math.max(p ? Math.hypot(p[0] - s.x, p[1] - s.y) : 0, this.miss * Math.exp((this.missAt - s.t) / GUESS_MEMORY));
            this.missAt = s.t;
        }
        if (this.miss > 0) g.h = Math.min(g.h, GUESS_LOOK * Math.sqrt(GUESS_MISS / this.miss));
        const end = g.at(g.h), last = this.segments[this.segments.length - 1];
        if (this.active && last && last.to === this.prev && !last.style.white) {
            let from = last.to;
            this.guessedFor = until;
            this.guessed = [g.at(g.h / 3), g.at(g.h * 2 / 3), end].map(p => {
                const to = Object.assign({}, last.to, {x: p[0], y: p[1], t: undefined}), seg = {from, to, style: last.style};
                from = to;
                return seg;
            });
        }
        return {x: end[0], y: end[1], state: s.state};
    };
    // The segments of the draw at time until: the line's, and after them the guess made for that very time.
    FastInk.prototype.shown = function (until) {
        return this.guessed && until === this.guessedFor ? this.segments.concat(this.guessed) : this.segments;
    };
    // The playout: when each sample shows, on this computer's clock. The Kindle reads the pen at an
    // even pace, but the samples reach the page unevenly (Wi-Fi, and the Kindle's own work); drawn as
    // they come, the line grows in jerks and the dot skips; held back until none can be late, it lags.
    // At each draw the newest sample is some age (past the least age seen, `base`), and the tip can show
    // no newer. With a hold of T ms it shows max(age, T) behind, and one left further behind by a late
    // moment comes back by a part of the way at each draw (PLAYOUT_CATCH). The hold (`delay`) is the T
    // that would have cost least over the draws of the last PLAYOUT_SPAN ms: the lag, and the unevenness,
    // PLAYOUT_EVEN times the square of how much the lag changed from each draw to the next. So the small
    // jitter of a good link is let through, bursts that keep coming are held for, and one freeze never
    // is (#630); a page drawn 60 times a second gets its own answer, not that of one drawn at 240.
    // The clock never runs backwards and stops `reach` ms past the newest sample (#635): from the sample on the
    // pen's way is guessed (FastInk.guess); with 0 nothing is. So samples are held for `reach` ms less (held),
    // and the guess fills what that leaves. White ink is never guessed: while the pen draws in it (plain) the
    // clock stops at the sample, or on a bursty link its line would stand and start.
    const PLAYOUT_EVEN = 12;   // (a step d ms too long or short costs what 1 ms of lag does over 12 d^2 ms)
    const PLAYOUT_CATCH = 15;  // (ms: what a stall left behind shrinks to a third in this,)
    const PLAYOUT_QUICK = 3;   // (at no more than this many times the pen's own pace)
    const PLAYOUT_SPAN = 1000, PLAYOUT_WEIGH = 100;  // (ms: the draws judged by, and how often)
    const PLAYOUT_MAX = 30;    // (ms: the longest hold; a longer stall shows as one, and is glided out of)
    const PLAYOUT_EASE = 100;  // (ms: a new hold comes in over about this)
    const PLAYOUT_GAP = 60, PLAYOUT_WAIT = 250;
    // (ms: how far the clock runs past the newest sample while the pen is in reach, one of REACHES, the page's
    // choice beside the latency readout, kept by this browser)
    const REACH = 8, REACHES = [0, 6, 8, 10];
    function liveReach(v) { return REACHES.find(ms => String(ms) === v) ?? REACH; }
    function Playout() { this.reach = REACH; this.reset(); }
    // newest: the newest sample's time; came: when it came; near: the pen was in reach. shown: the time the last
    // draw that was seen had, at shownAt; by: the place that drew it; given: the latest time any draw had.
    Playout.prototype.reset = function () {
        this.newest = null; this.near = false; this.came = 0;
        this.shown = null; this.shownAt = 0; this.by = ''; this.given = -Infinity;
        this.draws = []; this.base = 0; this.want = 0; this.wantAt = -Infinity; this.delay = 0;
        this.resume = null; this.before = null; this.down = null; this.plain = false;
    };
    // How far past the newest sample the clock runs, and how long samples are held back with that (ms).
    Playout.prototype.ahead = function () { return this.plain ? 0 : this.reach; };
    Playout.prototype.held = function () { return Math.max(0, this.delay - this.ahead()); };
    // t: the sample's time; down: it starts a stroke (LIVE_DOWN); near: the pen is in reach; plain: it draws ink
    // that is not guessed.
    Playout.prototype.arrive = function (t, now, down = false, near = true, plain = false) {
        if (down) this.down = t;
        // A gap in the samples (the pen away, then back): nothing to show between, so once the clock has
        // shown what came before it, it goes straight to the sample after (clock), never gliding across.
        if (this.newest !== null && t - this.newest > PLAYOUT_GAP && this.resume === null) {
            this.before = this.newest;
            this.resume = t;
        }
        if (this.newest === null || t > this.newest) this.newest = t;
        this.near = near;
        this.plain = plain;
        this.came = now;
    };
    // The timeline's time showing now (Infinity before any sample: draw what there is). Called once a draw.
    // by: the place that draws, or null for a draw nobody sees. In Safari two places ask in turn (#632): the
    // pen's video, 4 ms apart, and the canvases, in animation frames, of which one is over the other. Only
    // the one that is seen moves the clock on, each time by the time since it last did, and only its draws
    // are remembered: a hold weighed from steps of 4 and 16.7 ms together suits neither, and a draw between
    // two that are seen would stop the clock at samples the second no longer waits for. A draw not seen
    // is told the time one seen now would have, by a copy, and changes nothing. No draw is told an earlier
    // time than one before it (given), whichever place made it, so the pen never goes back as the video
    // comes and goes; the place that takes over starts its own remembering, with the hold as it was.
    Playout.prototype.clock = function (now, by = 'page') {
        if (this.newest === null) return Infinity;
        if (by === null) return this.given = Object.assign(new Playout(), this, {draws: this.draws.slice()}).clock(now, this.by);
        const age = now - this.newest, dt = Math.max(0, now - this.shownAt), ahead = this.ahead();
        // (a start, or a jump of either clock too long to glide over)
        const first = this.shown === null || Math.abs(now - this.base - this.delay + ahead - this.shown) > 2000;
        const fresh = first || (this.resume !== null && this.shown >= this.before);
        this.base = first ? age : Math.min(this.base, age);
        if (first || by !== this.by) {
            this.draws = [];
            this.by = by;
            if (!first) this.wantAt = now;  // (nothing to weigh by at first)
        }
        if (this.near) this.draws.push({at: now, age, dt, keep: Math.exp(-dt / PLAYOUT_CATCH), fresh: fresh || dt > PLAYOUT_GAP});
        while (this.draws.length && now - this.draws[0].at > PLAYOUT_SPAN) this.draws.shift();
        if (now - this.wantAt >= PLAYOUT_WEIGH) { this.wantAt = now; this.weigh(); }
        this.delay += (this.want - this.delay) * (1 - Math.exp(-dt / PLAYOUT_EASE));
        const reach = this.near ? ahead : 0;
        const ideal = now - this.base - this.delay + ahead, behind = ideal - this.shown - dt;
        let to;
        if (fresh) to = Math.max(ideal, this.resume === null ? this.newest : this.resume);
        // A stroke's first ink waits for nothing: none of it shows yet, so nothing jumps.
        else if (this.down !== null && this.down > this.shown - reach) to = Math.max(ideal, this.down);
        // Else on by the time since: a part of the way more while behind, at half the pace at least while ahead.
        else to = this.shown + dt + (behind > 0 ? Math.min(behind * (1 - Math.exp(-dt / PLAYOUT_CATCH)), dt * (PLAYOUT_QUICK - 1)) : Math.max(behind, -dt / 2));
        if (fresh) this.resume = null;
        this.down = null;
        this.shownAt = now;
        return this.shown = this.given = Math.max(this.given, Math.min(to, this.newest + reach));
    };
    // A draw of all that has come, whatever the clock (a hidden tab's video PiP: drawPen): none after it goes back.
    Playout.prototype.all = function () { if (this.newest !== null) this.given = Math.max(this.given, this.newest); };
    // The hold that would have cost least over the draws remembered (want), and their least age (base).
    Playout.prototype.weigh = function () {
        if (!this.draws.length) return;
        let base = Infinity, least = Infinity;
        for (const d of this.draws) if (d.age < base) base = d.age;
        this.base = base;
        // (the pen back from a pause: the one draw that ends it costs nothing at any hold, so the hold stays as it was)
        if (this.draws.every(d => d.fresh)) return;
        for (let hold = 0; hold <= PLAYOUT_MAX; hold++) {
            const to = base + hold;
            let x = to, cost = 0;
            for (const d of this.draws) {
                if (d.fresh || d.age - base > PLAYOUT_MAX) { x = to; continue; }  // (no hold hides that)
                const was = x;
                x = Math.max(d.age, to + (x - to) * d.keep);
                cost += (x - base) * d.dt + PLAYOUT_EVEN * (x - was) * (x - was);
                if (cost >= least) break;  // (it only grows)
            }
            if (cost < least) { least = cost; this.want = hold; }
        }
    };
    // Whether to draw at the next frame though nothing is left to play: a sample is awaited, and the clock
    // must run on meanwhile, or what a stall held back comes in one jump. For PLAYOUT_WAIT ms at most.
    Playout.prototype.waiting = function (now) { return this.near && now - this.came < PLAYOUT_WAIT; };
    // What each tool deposits, 0 (black) .. 255 (src/brush.c's look_of, by tool id): the quick
    // line's shade, before the picture's own look (inverted, the warm light, transparent paper).
    const INK_LEVEL = [38, 32, 12, 255, 110, 8, 5, 22, 14, 6];
    // A pixel of the Kindle's (0 ink .. 255 paper) as repaint() shows it, look being {invert, clear,
    // light}: [r, g, b, alpha]. White ink and the precise eraser bring the paper back (255): black
    // while inverted, else the light; with transparent paper, nothing.
    function shade(v, look) {
        const [r, g, b] = look.light, dark = 255 - v;
        if (look.clear) return look.invert ? [r, g, b, dark / 255] : [0, 0, 0, dark / 255];
        const lit = (look.invert ? dark : v) / 255;
        return [r * lit, g * lit, b * lit, 1];
    }
    // The look as a table (#616): the pixel each of the Kindle's levels shows as, by repaint()'s own
    // arithmetic before 2.5 (tests/live_browser_check.js keeps that loop as the reference: the same
    // pixels, to the bit), as one u32 a level in this machine's byte order, as a Uint32Array over
    // ImageData's bytes reads them. Inverted, the paper is black and the ink the light; with
    // transparent paper each pixel is the ink's color (black, or the light while inverted) as opaque
    // as it is dark. out: a table to fill again (a look step makes none).
    function lookTable(look, out) {
        const table = out || new Uint32Array(256), p = new Uint8ClampedArray(table.buffer);
        const [r, g, b] = look.light;
        for (let v = 0, i = 0; v < 256; v++, i += 4) {
            const dark = 255 - v, lit = (look.invert ? dark : v) / 255;
            if (look.clear) {
                if (look.invert) {
                    p[i] = r;
                    p[i + 1] = g;
                    p[i + 2] = b;
                } else p[i] = p[i + 1] = p[i + 2] = 0;
                p[i + 3] = dark;
            } else {
                p[i] = r * lit;
                p[i + 1] = g * lit;
                p[i + 2] = b * lit;
                p[i + 3] = 255;
            }
        }
        return table;
    }
    // Whether a look leaves the Kindle's pixels as they are (white light, not inverted, paper not clear).
    function plainLook(look) {
        return !look.clear && !look.invert && look.light[0] === 255 && look.light[1] === 255 && look.light[2] === 255;
    }
    // A rect of levels (plane, pw a row) in the look (table, lookTable's) into px, the pixels of a
    // canvas as big as plane (a Uint32Array over its ImageData's bytes).
    function lookRect(plane, pw, table, px, x, y, w, h) {
        for (let r = y; r < y + h; r++)
            for (let i = r * pw + x, end = i + w; i < end; i++) px[i] = table[plane[i]];
    }
    // A segment as far as the playout has reached (until, on the samples' timeline): whole, cut
    // short where until falls inside it, or null when it starts later.
    function played(s, until) {
        if (until === undefined || until >= s.to.t || s.to.t === undefined) return s;
        if (s.from.t === undefined || until < s.from.t || s.from === s.to) return null;
        const f = (until - s.from.t) / (s.to.t - s.from.t);
        const to = Object.assign({}, s.to, {x: s.from.x + (s.to.x - s.from.x) * f, y: s.from.y + (s.to.y - s.from.y) * f,
            width: s.from.width + (s.to.width - s.from.width) * f});
        return {from: s.from, to, style: s.style};
    }
    // Segments i..j-1 (one run) on c, in its own pixels with k to each of the screen's, as far as the
    // playout has reached. The panel stays above a stroke even when that stroke crosses it, while the
    // panel shows here (exclude).
    function strokeRun(c, segs, i, j, k, color, until, exclude = true) {
        const style = segs[i].style;
        c.save();
        c.scale(k, k);
        c.beginPath();
        c.rect(...style.clip);
        c.clip();
        if (exclude) {
            c.beginPath();
            c.rect(...style.clip);
            c.rect(...style.exclude);
            c.clip('evenodd');
        }
        c.strokeStyle = c.fillStyle = color;
        c.lineCap = c.lineJoin = 'round';
        for (let n = i; n < j; n++) {
            const s = played(segs[n], until);
            if (!s) break;
            c.lineWidth = (s.from.width + s.to.width) / 2;
            c.beginPath();
            if (s.from === s.to) { c.arc(s.to.x, s.to.y, s.to.width / 2, 0, Math.PI * 2); c.fill(); }
            else { c.moveTo(s.from.x, s.from.y); c.lineTo(s.to.x, s.to.y); c.stroke(); }
        }
        c.restore();
    }
    // The quick ink on ctx (cleared by the caller), run by run: a run is one stroke's segments in a
    // row with one style. A see-through one is drawn whole on layer ({canvas, ctx}, as big as ctx's
    // canvas, clear) at full strength, then laid over ctx once at its strongest opacity: segments laid
    // one over another at their own (a few to ten or more cover each pixel of a highlighter's band)
    // would add up to near black over the writing it highlights. Without a layer (the checks) each
    // segment goes straight on ctx.
    // until: the playout's time (Playout.clock): only what it has reached is drawn (all without it).
    // look.exclude false: the toolbar is switched off here, so the quick ink shows where it was.
    FastInk.prototype.draw = function (ctx, k, look, layer, until) {
        const segs = this.shown(until), exclude = look.exclude !== false;
        for (let i = 0, j; i < segs.length; i = j) {
            for (j = i + 1; j < segs.length && segs[j].style === segs[i].style && segs[j].from === segs[j - 1].to; j++) {}
            if (!played(segs[i], until)) continue;
            const style = segs[i].style;
            let opacity = 0;
            for (let n = i; n < j; n++) opacity = Math.max(opacity, segs[n].to.opacity);
            const [r, g, b, a] = shade(style.white ? 255 : (INK_LEVEL[style.tool] ?? INK_LEVEL[0]), look);
            // White ink on transparent paper takes the quick ink under it away, as it shows no paper.
            const out = style.white && look.clear;
            const color = 'rgb(' + r + ',' + g + ',' + b + ')', alpha = out ? opacity : opacity * a;
            if (!layer || (alpha >= 1 && !out)) {
                ctx.save();
                ctx.globalAlpha = alpha;
                if (out) ctx.globalCompositeOperation = 'destination-out';
                strokeRun(ctx, segs, i, j, k, color, until, exclude);
                ctx.restore();
                continue;
            }
            strokeRun(layer.ctx, segs, i, j, k, color, until, exclude);
            ctx.save();
            ctx.globalAlpha = alpha;
            ctx.globalCompositeOperation = out ? 'destination-out' : 'source-over';
            ctx.drawImage(layer.canvas, 0, 0);
            ctx.restore();
            layer.ctx.clearRect(0, 0, layer.canvas.width, layer.canvas.height);
        }
    };
    // Each of the m output columns (or rows) of an axis of n source pixels: the source pixels it
    // covers and how much of each (pairs), kept for the next call at the same sizes, as every batch
    // and frame asks for them again; and the across pass's buffer, grown as needed and kept.
    const spanCache = new Map();
    let midBuf = new Float32Array(0);
    function spanTable(n, m) {
        const key = n + ':' + m;
        let t = spanCache.get(key);
        if (t) return t;
        const k = n / m;
        t = [];
        for (let i = 0; i < m; i++) {
            const a = i * k, b = Math.min(a + k, n), cols = [];
            for (let s = Math.floor(a); s < b; s++) cols.push(s, (Math.min(b, s + 1) - Math.max(a, s)) / (b - a));
            t.push(cols);
        }
        if (spanCache.size >= 8) spanCache.delete(spanCache.keys().next().value);
        spanCache.set(key, t);
        return t;
    }
    // A sw x sh source drawn into dw x dh pixels, each output pixel the mean of the area of the source
    // it covers (alpha-weighted, for transparent paper): the browser's own scaling (of a canvas, a
    // video, and drawImage even at "high") picks pixels, so 1 px lines came out bright, dim or gone by
    // where they fell, and every line here keeps its weight. Only the output pixels that the source
    // rect d reaches; read(x, y, w, h) gives the source's RGBA pixels of a rect (getImageData's data),
    // asked once. Returns the output pixels as {x, y, w, h, data} (data: RGBA, for putImageData at x,
    // y), or null. under: [r, g, b] laid under it (a film with no transparency), else none.
    function areaAverage(read, sw, sh, dw, dh, d, under) {
        const kx = sw / dw, ky = sh / dh;
        const vx0 = Math.max(0, Math.floor(d.x / kx)), vy0 = Math.max(0, Math.floor(d.y / ky));
        const vx1 = Math.min(dw, Math.ceil((d.x + d.w) / kx)), vy1 = Math.min(dh, Math.ceil((d.y + d.h) / ky));
        if (vx1 <= vx0 || vy1 <= vy0) return null;
        // (The source rect read: what the output pixels' spans cover.)
        const xs = spanTable(sw, dw), ys = spanTable(sh, dh), lastX = xs[vx1 - 1], lastY = ys[vy1 - 1];
        const sx0 = xs[vx0][0], sy0 = ys[vy0][0];
        const sx1 = lastX[lastX.length - 2] + 1, sy1 = lastY[lastY.length - 2] + 1;
        const rw = sx1 - sx0, rh = sy1 - sy0, ow = vx1 - vx0, oh = vy1 - vy0;
        const src = read(sx0, sy0, rw, rh);
        // Across: rh rows of ow pixels, premultiplied.
        if (midBuf.length < rh * ow * 4) midBuf = new Float32Array(rh * ow * 4);
        const mid = midBuf;
        for (let r = 0; r < rh; r++)
            for (let o = 0; o < ow; o++) {
                const cols = xs[vx0 + o];
                let cr = 0, cg = 0, cb = 0, ca = 0;
                for (let j = 0; j < cols.length; j += 2) {
                    const i = (r * rw + cols[j] - sx0) * 4, wa = cols[j + 1] * src[i + 3];
                    cr += src[i] * wa;
                    cg += src[i + 1] * wa;
                    cb += src[i + 2] * wa;
                    ca += wa;
                }
                const m = (r * ow + o) * 4;
                mid[m] = cr;
                mid[m + 1] = cg;
                mid[m + 2] = cb;
                mid[m + 3] = ca;
            }
        // Down, then back from premultiplied (over under, where there is one).
        const p = new Uint8ClampedArray(ow * oh * 4);
        for (let o = 0; o < oh; o++) {
            const rows = ys[vy0 + o];
            for (let c = 0; c < ow; c++) {
                let cr = 0, cg = 0, cb = 0, ca = 0;
                for (let j = 0; j < rows.length; j += 2) {
                    const m = ((rows[j] - sy0) * ow + c) * 4, w = rows[j + 1];
                    cr += mid[m] * w;
                    cg += mid[m + 1] * w;
                    cb += mid[m + 2] * w;
                    ca += mid[m + 3] * w;
                }
                const q = (o * ow + c) * 4;
                if (under) {
                    const a = ca / 255;
                    p[q] = cr / 255 + under[0] * (1 - a);
                    p[q + 1] = cg / 255 + under[1] * (1 - a);
                    p[q + 2] = cb / 255 + under[2] * (1 - a);
                    p[q + 3] = 255;
                    continue;
                }
                if (ca > 0) {
                    p[q] = cr / ca;
                    p[q + 1] = cg / ca;
                    p[q + 2] = cb / ca;
                }
                p[q + 3] = ca;
            }
        }
        return {x: vx0, y: vy0, w: ow, h: oh, data: p};
    }
    // areaAverage of the Kindle's picture as the page has it before its look (raw: the tiles' gray
    // PNGs over white, the layers' gray over them, so opaque and gray): one level a pixel, its red,
    // into plane (dw x dh levels, kept by the caller), only the output pixels the source rect d
    // reaches. The look is laid on after (lookRect): tint and inversion are the same sum on every
    // pixel (a level times the light, or 255 less it), so they commute with the mean, and with
    // transparent paper the alpha-weighted mean of the ink's one color is that color at the mean of
    // its opacity, which is 255 less the mean level. Each source row's across pass is made once (two
    // output rows share the row between them), and the source is read BAND rows at a time, so no read
    // is larger than a band of the rect. Returns the output rect {x, y, w, h}, or null.
    const BAND = 64;
    let acrossBuf = new Float32Array(0), downBuf = new Float32Array(0);
    function grayAverage(read, sw, sh, dw, dh, d, plane) {
        const kx = sw / dw, ky = sh / dh;
        const vx0 = Math.max(0, Math.floor(d.x / kx)), vy0 = Math.max(0, Math.floor(d.y / ky));
        const vx1 = Math.min(dw, Math.ceil((d.x + d.w) / kx)), vy1 = Math.min(dh, Math.ceil((d.y + d.h) / ky));
        if (vx1 <= vx0 || vy1 <= vy0) return null;
        const xs = spanTable(sw, dw), ys = spanTable(sh, dh), lastX = xs[vx1 - 1], lastY = ys[vy1 - 1];
        const sx0 = xs[vx0][0], sx1 = lastX[lastX.length - 2] + 1, sy1 = lastY[lastY.length - 2] + 1;
        const rw = sx1 - sx0, ow = vx1 - vx0, oh = vy1 - vy0;
        if (dw === sw && dh === sh) {  // (one source pixel each: its level)
            for (let y = vy0; y < vy1; y += BAND) {
                const n = Math.min(BAND, vy1 - y), src = read(vx0, y, ow, n);
                for (let r = 0; r < n; r++)
                    for (let c = 0, i = r * ow * 4, o = (y + r) * dw + vx0; c < ow; c++, i += 4) plane[o + c] = src[i];
            }
            return {x: vx0, y: vy0, w: ow, h: oh};
        }
        if (acrossBuf.length < ow) {
            acrossBuf = new Float32Array(ow);
            downBuf = new Float32Array(ow);
        }
        const across = acrossBuf, down = downBuf;
        let src = null, bandY = 0, bandH = 0, made = -1;  // (made: the source row across holds)
        for (let o = vy0; o < vy1; o++) {
            const rows = ys[o];
            down.fill(0, 0, ow);
            for (let j = 0; j < rows.length; j += 2) {
                const sy = rows[j], wy = rows[j + 1];
                if (sy !== made) {
                    if (!src || sy >= bandY + bandH) {
                        bandY = sy;
                        bandH = Math.min(BAND, sy1 - sy);
                        src = read(sx0, bandY, rw, bandH);
                    }
                    const row = (sy - bandY) * rw;
                    for (let c = 0; c < ow; c++) {
                        const cols = xs[vx0 + c];
                        let sum = 0;
                        for (let k = 0; k < cols.length; k += 2) sum += src[(row + cols[k] - sx0) * 4] * cols[k + 1];
                        across[c] = sum;
                    }
                    made = sy;
                }
                for (let c = 0; c < ow; c++) down[c] += across[c] * wy;
            }
            const at = o * dw + vx0;
            for (let c = 0; c < ow; c++) plane[at + c] = down[c];
        }
        return {x: vx0, y: vy0, w: ow, h: oh};
    }
    // (seen: when the page last came into sight. What the pen did before that is in no age: add)
    function PaintAges() { this.seen = -Infinity; this.reset(); }
    PaintAges.prototype.reset = function () { this.best = Infinity; this.samples = []; this.tiles = []; };
    PaintAges.prototype.sync = function (start, end, server) {
        if (end < start || end - start >= this.best) return;
        this.best = end - start; this.mid = (start + end) / 2; this.server = server;
    };
    PaintAges.prototype.age = function (now, ms) {
        return this.best < Infinity ? now - this.mid + ((this.server - ms) | 0) : null;
    };
    PaintAges.prototype.add = function (list, now, ms) {
        const age = this.age(now, ms);
        if (age === null || !Number.isFinite(age) || now - age < this.seen) return;
        list.push(age); if (list.length > 1000) list.shift();
    };
    // The best of a round of answers ([start, end, server]) in the clock's place, once the round is over: the clock
    // before it goes on till then. One alone may have waited on its way, and each age by it would be wrong by half of that.
    PaintAges.prototype.round = function (answers) {
        if (!answers.length) return;
        this.best = Infinity;
        for (const a of answers) this.sync(...a);
    };
    PaintAges.prototype.stats = function (list) {
        if (!list.length) return null;
        const sorted = new Float64Array(list).sort(), n = sorted.length;  // (by number, in the browser's own code: this is asked at every draw)
        return [sorted[Math.floor((n - 1) * .5)], sorted[Math.floor((n - 1) * .9)], sorted[n - 1]];
    };

    // When the request for path that began at start and was answered by end was on its way: [when it left,
    // when its answer's first byte came], from the newest of the browser's records of requests (Resource
    // Timing entries) that is its own; null without one, or where the times in it are missing, zero (a
    // browser that gives none) or in no order.
    function requestTimes(entries, path, start, end) {
        for (let i = entries.length - 1; i >= 0; i--) {
            const e = entries[i];
            if (!String(e.name).endsWith(path) || !(e.startTime >= start - 1)) continue;  // (1: the clock's steps)
            const left = e.requestStart, came = e.responseStart;
            return left > 0 && left >= start - 1 && came >= left && came <= end + 1 ? [left, came] : null;
        }
        return null;
    }

    // The browser's logical key names match shortcuts.ini. codeNNN bindings use KeyboardEvent.code
    // for punctuation/function keys; letters follow the owner's keyboard layout.
    function liveKeyCode(e) {
        const rows = [['1234567890', 2], ['qwertyuiop', 16], ['asdfghjkl', 30], ['zxcvbnm', 44]];
        const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
        for (const [letters, first] of rows) {
            const i = letters.indexOf(key);
            if (key.length === 1 && i >= 0) return first + i;
        }
        const names = {ArrowLeft: 105, ArrowRight: 106, ArrowUp: 103, ArrowDown: 108, PageUp: 104, PageDown: 109,
            ' ': 57, Enter: 28, Tab: 15, Escape: 1, Home: 102, End: 107, BrowserBack: 158,
            AudioVolumeUp: 115, AudioVolumeDown: 114, MediaPlayPause: 164, MediaTrackNext: 163, MediaTrackPrevious: 165};
        if (names[key]) return names[key];
        const physical = {Minus: 12, Equal: 13, Backspace: 14, BracketLeft: 26, BracketRight: 27,
            Semicolon: 39, Quote: 40, Backquote: 41, Backslash: 43, Comma: 51, Period: 52, Slash: 53,
            Insert: 110, Delete: 111, F11: 87, F12: 88};
        if (/^F([1-9]|10)$/.test(e.code)) return 58 + Number(e.code.slice(1));
        return physical[e.code] || 0;
    }
    function keyEditing(target) {
        return !!target && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName || '') ||
            !!(target.closest && target.closest('[contenteditable]:not([contenteditable="false"])')));
    }
    function liveKeyMods(e) {
        return (e.ctrlKey ? 1 : 0) | (e.shiftKey ? 2 : 0) | (e.altKey ? 4 : 0) | (e.metaKey ? 8 : 0);
    }
    // One request in flight, at most 32 waiting; no retry of a key whose result is unknown.
    // Heartbeats renew hold-eraser alone, never repeat an action. Failure lets the server lease end.
    function LiveKeyboard(bindings, send, failed) {
        this.bindings = bindings;
        this.held = new Map();
        this.pending = [];
        this.busy = false;
        this.send = send;
        this.failed = failed;
    }
    LiveKeyboard.prototype.pump = async function () {
        if (this.busy) return;
        this.busy = true;
        try {
            while (this.pending.length) await this.send(this.pending.shift());
        } catch (e) {
            this.pending.length = 0;
            this.held.clear();
            this.failed();
        } finally { this.busy = false; }
    };
    LiveKeyboard.prototype.enqueue = function (code, mods, phase) {
        if (this.pending.length >= 32) return false;
        this.pending.push([code, mods, phase]);
        this.pump();
        return true;
    };
    LiveKeyboard.prototype.down = function (e) {
        if (e.defaultPrevented || e.isComposing || e.keyCode === 229 || keyEditing(e.target) ||
            (e.getModifierState && e.getModifierState('AltGraph'))) return false;
        const code = liveKeyCode(e), mods = liveKeyMods(e), id = e.code || String(code);
        const binding = this.bindings.find(b => b.code === code && b.mods === mods);
        if (!binding) return false;
        e.preventDefault();
        if (e.repeat || this.held.has(id) || this.held.size >= 16) return true;
        if (this.enqueue(code, mods, 1)) this.held.set(id, binding);
        return true;
    };
    LiveKeyboard.prototype.up = function (e) {
        const id = e.code || String(liveKeyCode(e)), held = this.held.get(id);
        if (!held) return;
        e.preventDefault();
        this.held.delete(id);
        this.enqueue(held.code, held.mods, 0);
    };
    LiveKeyboard.prototype.release = function () {
        for (const held of this.held.values()) this.enqueue(held.code, held.mods, 0);
        this.held.clear();
    };
    LiveKeyboard.prototype.renew = function () {
        for (const held of this.held.values()) if (held.action === 'hold-eraser') this.enqueue(held.code, held.mods, 2);
    };

    // Whether a held key still needs its lease renewed (hold-eraser), so the renewals' timer runs
    // only while one does.
    LiveKeyboard.prototype.holding = function () {
        for (const held of this.held.values()) if (held.action === 'hold-eraser') return true;
        return false;
    };

    // The picture's size on this screen (the size engine). size: {mode: 'fit'} (the whole page in
    // the room), {mode: 'width'} (the page's width), or {mode: 'scale', k}: k device pixels to each
    // of the Kindle's (1 is Actual size, 100%). As the browser remembers it: 'fit', 'width' or k;
    // anything else is Fit, and k is kept to ZOOMS' ends.
    const ZOOMS = [0.25, 1 / 3, 0.5, 2 / 3, 0.75, 1, 1.5, 2];
    const ZOOM_MIN = ZOOMS[0], ZOOM_MAX = ZOOMS[ZOOMS.length - 1];
    function liveSize(v) {
        if (v === 'width') return {mode: 'width'};
        const k = Number(v);
        if (v === null || v === undefined || v === '' || !Number.isFinite(k) || k <= 0) return {mode: 'fit'};
        return {mode: 'scale', k: Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, k))};
    }
    function sizeValue(size) { return size.mode === 'scale' ? String(size.k) : size.mode; }
    // A size in a room of room x tall CSS pixels, for an rw x rh screen at ratio device pixels to a
    // CSS pixel: {cssW, cssH} on the page, {w, h} the canvas's pixels, which are never more than the
    // Kindle's own (above that, up: the browser enlarges them, pixelated, so the e-ink pixels stay
    // crisp and 200% costs no canvas four times the screen), and k, the device pixels it shows to
    // each of the Kindle's (the size it says).
    function viewSize(size, room, tall, rw, rh, ratio) {
        let cssW, cssH;
        if (size.mode === 'scale') {
            cssW = Math.max(1, Math.round(rw * size.k)) / ratio;
            cssH = Math.max(1, Math.round(rh * size.k)) / ratio;
        } else {
            const s = size.mode === 'width' ? room / rw : Math.min(room / rw, tall / rh);
            cssW = Math.max(1, Math.floor(rw * s));
            cssH = Math.max(1, Math.floor(rh * s));
        }
        const dw = Math.max(1, Math.round(cssW * ratio)), dh = Math.max(1, Math.round(cssH * ratio));
        const up = dw > rw || dh > rh;
        return {cssW, cssH, w: up ? rw : dw, h: up ? rh : dh, up, k: dw / rw};
    }
    // The next preset from k: up (dir > 0) or down, at the ends the end.
    function zoomStep(k, dir) {
        if (dir > 0) return ZOOMS.find(z => z > k + 1e-3) || ZOOM_MAX;
        return [...ZOOMS].reverse().find(z => z < k - 1e-3) || ZOOM_MIN;
    }
    // How far to scroll (dx, dy) so the point at (cx, cy) on the picture, which was at rect before
    // (its client rect: left, top, width, height), is under (cx, cy) again now it is at rect after.
    function anchorScroll(before, after, cx, cy) {
        const fx = before.width ? (cx - before.left) / before.width : 0.5;
        const fy = before.height ? (cy - before.top) / before.height : 0.5;
        return {dx: after.left - (cx - fx * after.width), dy: after.top - (cy - fy * after.height)};
    }
    // Which picture in picture this browser has: 'document' (Document Picture-in-Picture: the page's
    // own canvases in a window that floats, drawn at its pixels; a secure page only), 'video' (a
    // video of the picture that the browser floats: Safari, Chromium on plain http, and Firefox 159
    // on, which has the API too), 'firefox' (an older Firefox: no API, but Firefox floats a video
    // from its own button on it), else 'popout' (a window of its own, which does not float), or ''
    // for none. pipTiers: every one it has, in that order: where one fails (#617) the next is tried.
    function pipTiers(win) {
        const out = [];
        if (win.documentPictureInPicture && win.documentPictureInPicture.requestWindow) out.push('document');
        const canvas = win.HTMLCanvasElement && win.HTMLCanvasElement.prototype.captureStream;
        if (canvas && win.document && win.document.pictureInPictureEnabled && win.HTMLVideoElement &&
            win.HTMLVideoElement.prototype.requestPictureInPicture) out.push('video');
        if (canvas && win.navigator && /Firefox\//.test(win.navigator.userAgent || '')) out.push('firefox');
        if (win.open) out.push('popout');
        return out;
    }
    function pipTier(win) { return pipTiers(win)[0] || ''; }
    // What asks a canvas capture for its next frame: the track's requestFrame (Chromium, Safari),
    // else the stream's (Firefox has it on the CanvasCaptureMediaStream, not on the track), else
    // null: such a browser gets a capture that takes frames by itself (captureStream(30)).
    function frameRequester(stream, track) {
        if (track && typeof track.requestFrame === 'function') return () => track.requestFrame();
        if (stream && typeof stream.requestFrame === 'function') return () => stream.requestFrame();
        return null;
    }
    // Whether the pen shows in a video of its own over the picture (#632), and video picture in
    // picture as the samples come: in WebKit's own engine alone (Safari on a Mac or an iPad, and the
    // browsers and views there with Safari's engine inside: CriOS, FxiOS), which gives a page 60
    // animation frames a second on any display, while a video of a canvas shows what it is sent as
    // it is sent. Not Chromium (whose AppleWebKit and Safari are only names), Electron or Firefox:
    // there nothing is drawn, timed or made otherwise than before. asks(): whether the canvas capture
    // sends a frame when asked (framesOnRequest), tried last, as it makes a canvas.
    function penVideoIn(win, asks) {
        const nav = win.navigator || {}, ua = String(nav.userAgent || '');
        if (!/AppleWebKit\//.test(ua) || !/Mac OS X/.test(ua) || /(Chrome|Chromium|Edg|OPR|Electron|Firefox)\//.test(ua)) return false;
        if (!/^Apple/.test(nav.vendor || '')) return false;  // (another engine under Safari's name: Google's, or Firefox's, which is empty)
        const canvas = win.HTMLCanvasElement && win.HTMLCanvasElement.prototype;
        const video = win.HTMLVideoElement && win.HTMLVideoElement.prototype;
        return !!(canvas && canvas.captureStream && video && video.requestVideoFrameCallback && asks());
    }
    // The size for an rw x rh screen's video in w x h pixels, in the screen's own ratio: Safari gives
    // the picture in picture window the video's shape, and each side rounded on its own is off it (a
    // window 90 pixels wide by up to 0.9%: a bar along one side). Of the widths a little under the
    // largest that fits, the one whose height comes closest to a whole number: exact within three of
    // them for a 3:4 screen. At most the screen's own pixels. off: how far off the ratio is, a part of it.
    function ratioFit(rw, rh, w, h) {
        const most = Math.max(1, Math.floor(rw * Math.min(1, w / rw, h / rh) + 1e-6));
        let best = null;
        for (let ow = most; ow >= Math.max(1, Math.min(most - 8, most * 0.97)); ow--) {
            const oh = Math.max(1, Math.round(ow * rh / rw)), off = Math.abs(ow * rh / (oh * rw) - 1);
            if (!best || off < best.off - 1e-9) best = {w: ow, h: oh, off};
        }
        return best;
    }
    // The size once the window is known, w x h pixels of px to a CSS pixel (it tells its size in whole CSS
    // pixels, so it may be one larger). In the picture's shape, as Safari makes it: the window's own
    // width and the height that goes with it, half a pixel off the ratio at most, so the video is
    // drawn at its own pixels (scaled by even 1%, 1 px lines come out uneven). In another shape (the
    // screen has just turned, and the window follows the video): ratioFit's.
    function windowFit(rw, rh, w, h, px) {
        if (Math.abs(w * rh / rw - h) > px * (1 + rh / rw) + 1) return ratioFit(rw, rh, w, h);
        const ow = Math.max(1, Math.round(Math.min(rw, w, (h + px) * rw / rh)));
        return {w: ow, h: Math.max(1, Math.round(ow * rh / rw))};
    }

    // A pop-out (or a Document Picture-in-Picture window) adopts the live picture alone (root: its
    // stage), leaving a placeholder in the original tab, whose controls stay where they are. It
    // never navigates to /live or clones scripts/canvases, so the same streams and recorder stay.
    class LivePopout {
        constructor(opener, doc, root, words, changed) {
            Object.assign(this, {opener, doc, root, words, changed, win: null, placeholder: null, mode: ''});
        }
        open(width = 600, height = 800) {
            if (this.win && !this.win.closed) { this.win.focus(); return true; }
            let win = null;
            try { win = this.opener.open('', '', 'popup,width=' + width + ',height=' + height); } catch (e) { /* refused */ }
            if (!win) return false;
            return this.adopt(win, 'popout');
        }
        adopt(win, mode) {
            const doc = win.document;
            doc.title = this.doc.title;
            for (const node of this.doc.querySelectorAll('link[rel="stylesheet"], style')) {
                const copy = node.cloneNode(true);
                if (node.href) copy.href = node.href;
                doc.head.append(copy);
            }
            doc.body.className = this.doc.body.className + ' pip';
            doc.body.style.cssText = this.doc.body.style.cssText;
            const placeholder = this.doc.createElement('div');
            placeholder.className = 'popout-placeholder';
            const text = this.doc.createElement('p');
            text.textContent = this.words.popoutActive;
            const back = this.doc.createElement('button');
            back.type = 'button'; back.textContent = this.words.popoutReturn;
            back.addEventListener('click', () => this.close());
            placeholder.append(text, back);
            this.root.replaceWith(placeholder);
            doc.body.append(this.root);
            this.win = win; this.placeholder = placeholder; this.mode = mode;
            win.addEventListener('pagehide', () => this.close());
            this.changed(); win.focus();
            return true;
        }
        close() {
            const win = this.win;
            if (!win) return;
            this.win = null;
            this.mode = '';
            // (Some browsers detach the child document before delivering its final pagehide: the
            // retained root/canvases still return.)
            this.placeholder.replaceWith(this.root);
            this.placeholder = null;
            this.changed();
            if (!win.closed) win.close();
        }
    }

    if (typeof module !== 'undefined' && module.exports) {
        module.exports = {Frames, lightColor, liveBrightness, liveWarmth, pictureLight, BRIGHT_MIN, LOOK_WARMTH, LOOK_BRIGHT, readPen, penMark, drawMark,
            filmFit, recordType, H264, filmConfig, filmChoices, annexbNals, annexbSample, avcCOf, mp4Boxes, MP4_SCALE,
            CodecRecorder, readStyle, readSamples, FastInk, Playout, liveReach, Timeline, inkWidth, PaintAges, requestTimes, shade, INK_LEVEL, areaAverage, DOT_SIZES, DOT_COLORS,
            lookTable, plainLook, lookRect, grayAverage, BAND,
            dotColor, dotSize, liveKeyCode, liveKeyMods, keyEditing, LiveKeyboard, LivePopout, ZOOMS, liveSize, sizeValue,
            viewSize, zoomStep, anchorScroll, pipTier, pipTiers, frameRequester, penVideoIn, ratioFit, windowFit};
        return;
    }

    const words = window.GRIMOIRE_LIVE_WORDS;
    const host = document.getElementById('live');
    if (!host || !words) return;
    if (!window.fetch || !window.ReadableStream || !window.createImageBitmap) {
        host.textContent = words.old;
        return;
    }
    // The canvases read back at every batch live in memory (willReadFrequently), so their
    // getImageData and the draws between them never go to the GPU and back; view, the picture as
    // shown, stays on the GPU.
    const cpu = {willReadFrequently: true};
    const page = document.createElement('canvas');     // the screen as the tiles have it: the page under the layers
    const pageCtx = page.getContext('2d', cpu);
    const raw = document.createElement('canvas');      // the screen as the Kindle has it, the layers switched on over the page
    const rawCtx = raw.getContext('2d', cpu);
    // How the page shows it, at its size, in its look: what Record takes, so made only while it
    // records (0 x 0 otherwise, #616: one canvas of the screen's size fewer in memory).
    const shown = document.createElement('canvas');
    const shownCtx = shown.getContext('2d', cpu);
    const view = document.createElement('canvas');     // the picture at the size it takes on this screen, in its look
    const viewCtx = view.getContext('2d');
    view.className = 'screen';
    const penLayer = document.createElement('canvas'); // the pen over view: never in its averaged pixels
    const penCtx = penLayer.getContext('2d');
    penLayer.className = 'pen';
    const stage = document.createElement('div');       // the picture: all that a pop-out or PiP window takes
    stage.className = 'stage';
    const inkLayer = document.createElement('canvas');
    const inkCtx = inkLayer.getContext('2d');
    inkLayer.className = 'pen';
    stage.append(view, inkLayer, penLayer);
    const viewport = document.createElement('div');    // the room the picture has: it scrolls when larger
    viewport.className = 'viewport';
    viewport.append(stage);
    const ink = new FastInk(), ages = new PaintAges(), playout = new Playout();
    // penEpoch: the ink epoch /live/pen is in (0 before its hello); tileInk: the one the picture as
    // drawn is in (the newest painted batch's), so quick ink is drawn only over the screen it was
    // drawn on: a page turned, a pinch or a turn shows none until the picture has caught up.
    // batchAck, batchAckMs, batchInk: what the batches read since the last paint vouch for, taken by
    // the next one (painted); paintedAck, paintedInk: what the painted picture holds, for a new or
    // reset pen stream to start from. tileHellos: how many tile hellos came (runFast waits for one).
    let penEpoch = 0, tileInk = 0, fastConnected = false, paintSamples = [], debug = false, monitor = false;
    const touched = [];  // (when the pen touched, by the Kindle's ms: the samples no painted batch has had yet)
    let batchAck = 0, batchAckMs = 0, batchInk = 0, paintedAck = 0, paintedAckMs = 0, paintedInk = 0, layer = null;
    let tileHellos = 0, helloWaiters = [], penW = 0, penH = 0;
    // The layers (frame 9) as the stream has them: [{x, y, w, h, bmp}] (w 0: not on the screen), drawn
    // in this order, and whether each shows here (layerOn: the toolbar and the clock and battery corner,
    // both by default, each with its switch; the toast, TOAST, always: 2.0.0-beta.2, the owner: "Enable
    // toasts on the live view display. they don't show up now.").
    const TOAST = 2;
    const layers = [0, 1, TOAST].map(() => ({x: 0, y: 0, w: 0, h: 0, bmp: null}));
    const layerOn = [true, true, true];
    // size: the picture's size (liveSize), remembered; Monitor mode and a pop-out or PiP window fit
    // it whatever it is. shownSize: viewSize's answer at the last layout. bright: the picture's
    // brightness (liveBrightness), as this browser keeps it until the Kindle says (fetchLook).
    let size = {mode: 'fit'}, shownSize = null, bright = LOOK_BRIGHT;
    try {
        layerOn[0] = localStorage.getItem('grimoire.layer.toolbar') !== '0';
        layerOn[1] = localStorage.getItem('grimoire.layer.status') !== '0';
        DOT.color = dotColor(localStorage.getItem('grimoire.dot.color'));
        DOT.size = dotSize(localStorage.getItem('grimoire.dot.size'));
        size = liveSize(localStorage.getItem('grimoire.live.size'));
        bright = liveBrightness(localStorage.getItem('grimoire.live.brightness'));
        playout.reach = liveReach(localStorage.getItem('grimoire.live.ahead'));
    } catch (e) { /* private browsing: the defaults */ }
    const latency = document.createElement('div');  // the latency readout, and beside it how far ahead the line is drawn
    latency.className = 'latency';
    latency.hidden = true;
    const meter = document.createElement('output');
    latency.append(meter);
    try { monitor = localStorage.getItem('grimoire.monitor') === '1'; } catch (e) { /* private browsing */ }
    const film = document.createElement('canvas');     // shown with the pen on it: recording only
    const filmCtx = film.getContext('2d');
    // pen: where the Kindle's pen is drawn (its guess's end: drawPen), null while away; penReal: where it is by its
    // samples, which a recording takes; penShown, filmPen: its marks drawn on
    // the page and in film now, to take away; fitIn: shown's place in film (filmFit); flat: a
    // recording that is no WebM (an MP4), which has no transparency, so film has the paper drawn in
    // while Transparent paper is on; h264: the codec VideoEncoder takes at the screen's size
    // (probeH264: its first choice VideoEncoder takes), null for none, undefined while not known yet.
    // A pop-out moves the same live picture to another window; film is for recording only.
    let pen = null, penReal = null, showPen = true, penShown = null, penQueued = false, filmPen = null;
    let fitIn = {k: 1, x: 0, y: 0}, flat = false, recordAs = null, h264, probing = '';
    const popout = new LivePopout(window, document, stage, words, () => {
        pipButton.setAttribute('aria-pressed', String(!!popout.win || vpip.on));
        keyboard.release();
        pvidDrop();
        rafAsked = false;  // (a frame asked of a window now closed never comes)
        inSight();
        layout();
        presentSoon(0, 0, raw.width, raw.height);
    });
    function activeWindow() { return popout.win || window; }
    function activeDocument() { return popout.win ? popout.win.document : document; }
    let unseen = document.hidden;  // (the page the picture is in was out of sight when last heard of: inSight)
    // Nobody sees the picture, and no frame draws it: its page is out of sight and no video floats.
    function unwatched() { return activeDocument().hidden && !vpip.on; }
    // The pages' bodies: this tab's and a pop-out's (or PiP window's), which wear the same look.
    function bodies(fn) {
        fn(document.body);
        if (popout.win) fn(popout.win.document.body);
    }
    function animationFrame(fn) {
        const win = activeWindow();
        return win.requestAnimationFrame ? win.requestAnimationFrame(fn) : requestAnimationFrame(fn);
    }
    // A timer of the window the picture is in (which the browser slows down only when it is hidden).
    function later(ms, fn) {
        const win = activeWindow();
        return win.setTimeout ? win.setTimeout(fn, ms) : setTimeout(fn, ms);
    }
    // Timers a hidden tab does not slow down: a Worker's (made from a Blob, so nothing is fetched),
    // asked once each, else later's. The held eraser's lease renewals and video PiP's frames run on
    // them: the browser slows a hidden tab's own timers to once a second, then once a minute.
    const ticker = {worker: null, next: 1, waiting: new Map(), after(ms, fn) {
        if (this.worker === null) {
            this.worker = false;
            try {
                if (window.Worker && window.URL && URL.createObjectURL) {
                    const src = 'onmessage=function(e){setTimeout(function(){postMessage(e.data[0])},e.data[1])}';
                    this.worker = new Worker(URL.createObjectURL(new Blob([src], {type: 'text/javascript'})));
                    this.worker.onmessage = e => {
                        const f = this.waiting.get(e.data);
                        this.waiting.delete(e.data);
                        if (f) f();
                    };
                }
            } catch (e) { this.worker = false; }
        }
        if (!this.worker) { later(ms, fn); return; }
        this.waiting.set(this.next, fn);
        this.worker.postMessage([this.next++, ms]);
    }};
    addEventListener('pagehide', () => popout.close());
    const failedFilms = new Set();                     // (choices an encoder refused once it began)
    // One frame's work, once an animation frame at most (frameSoon): the layout if it was asked
    // (layoutQueued; approx: while a resize lasts), the look a slider asked (lookQueued), the batches
    // read since the last frame composed (stale, in raw's pixels), the changed rect (dirty, in raw's
    // pixels too) drawn where the picture is, the batches' quick ink retired, and the pen
    // drawn (penQueued). A burst of batches after a Wi-Fi stall is one compose; a hidden tab has no
    // frames, so its work waits and runs once when it shows again (but a recording composes at once:
    // composeSoon).
    // vpip: video picture in picture's parts and state (vpipMake).
    const vpip = {made: false, on: false, firefox: false, video: null, track: null, out: null, outCtx: null,
        base: null, baseCtx: null, pic: null, unit: 1, win: null, away: null, refit: false, keep: 0, frame: null,
        over: null, changed: null, whole: true, last: {}, scratch: null, scratchCtx: null, onRequest: undefined, waited: false};
    // penVideo: penVideoIn's answer for this browser, asked once. pvid: the pen's video's parts and
    // state (pvidFrame). live: the pen is near, or was a moment ago; shown: the video covers the
    // canvases; off: it failed, and is not tried again until the pen comes back; sent: its frames that are
    // right as things stand and not presented yet, oldest first ({at: when it was drawn, under: how many
    // animation frames, frameCount, the canvases had had then}); presented: how many of them have been
    // since it was hidden; waits: since when a frame sent has not been presented (0: none is out);
    // last: what its last frame shows (videoStill; vpip's too).
    const penVideo = penVideoIn(window, framesOnRequest);
    const pvid = {live: false, shown: false, off: false, video: null, track: null, out: null, outCtx: null, pic: null, layer: null, unit: 1,
        frame: null, seen: null, over: null, changed: null, whole: true, last: {}, sent: [], presented: 0, waits: 0, asked: false,
        watched: false, restAt: 0, resting: false};
    // (rafAsked, tickAsked: a frame asked of each clock and not come yet, so a hidden tab, whose
    // animation frames wait, piles up no requests. nowAsked, nowFraming, nowAt, nowHeavy: the same
    // for a hidden tab's video PiP, below.)
    let frameQueued = false, framing = false, layoutQueued = false, layoutApprox = false, stale = null, dirty = null;
    let frameAt = -Infinity, rafAsked = false, tickAsked = false, nowAsked = false, nowFraming = false, nowAt = -Infinity, nowHeavy = false;
    const NOW_GAP = 8;  // (ms: a hidden PiP's frames for the pen moving on, at most one this often)
    let frameCount = 0;  // (how many frames there have been, the last at frameAt)
    // The quick clock (#632, penVideo only): the pen's video, and video PiP while this tab shows, are
    // drawn in a microtask once the read that brought something is done with (quickSoon), at most
    // once in QUICK_GAP ms. One that took long (a page turn, a stall) leaves the page as long again
    // for the rest, QUICK_REST ms at most (quickGap, from its start), so no run of slow ones holds
    // the page. What comes sooner, and what the playout has still to show, waits for a timer of the
    // rest of that (quickLater); an animation frame asks too, so a timer the browser holds back costs one
    // frame at most. All ask quickRun, which draws only when it is time, so no two draw the same.
    // quickWant: something is to be drawn; quickIdle: nothing yet, only the playout's clock is to go on
    // (Playout.waiting); quickAsked, quickTimer: a microtask, a timer is out;
    // quickPort: the message channel's end that quickLater posts to (null: not asked for yet).
    const QUICK_GAP = 4, QUICK_REST = 16;
    let quickWant = false, quickIdle = false, quickAsked = false, quickTimer = false, quickPort = null, quickAt = -Infinity, quickGap = QUICK_GAP;
    function quickOn() { return penVideo && !activeDocument().hidden && (vpip.on || pvid.live); }
    function quickSoon() {
        quickWant = true;
        quickIdle = false;
        if (quickAsked) return;
        quickAsked = true;
        Promise.resolve().then(() => { quickAsked = false; quickRun(); });
    }
    function quickRun() {
        if (!quickWant) return;
        if (!quickOn() || (!vpip.on && !pvidReady())) { quickWant = false; return; }
        const now = performance.now(), wait = quickAt + quickGap - now;
        if (wait > 0) {
            quickLater();
            return;
        }
        quickWant = false;
        quickAt = now;
        const waits = pictureWaits();
        if (!vpip.on) pvidFrame(now, waits);
        else if (waits) drawPen();
        else frame();
        if (waits) pictureAfter();
        const took = performance.now() - now;
        quickGap = Math.max(QUICK_GAP, took + Math.min(QUICK_REST, took));
    }
    // The timer for the rest of the gap, asked for from a message: each frame is drawn by the timer the one
    // before asked for, and after ten in such a chain WebKit makes every timer 4 ms at least, so frames
    // of 1 ms came 6 to 8 ms apart. A message is no timer, and the chain starts again at it.
    function quickLater() {
        if (quickTimer) return;
        quickTimer = true;
        if (quickPort === null) {
            const c = typeof MessageChannel === 'function' ? new MessageChannel() : null;
            if (c) c.port1.onmessage = quickSet;
            quickPort = c ? c.port2 : false;
        }
        if (quickPort) quickPort.postMessage(0);
        else quickSet();
    }
    function quickSet() {
        const wait = quickAt + quickGap - performance.now(), due = () => { quickTimer = false; quickRun(); };
        if (wait > 0) later(wait, due);
        else due();
    }
    // Where the browser draws the picture (byBrowser, #641) a quick frame goes without what a batch has just brought, and
    // that is begun once the frame is sent: WebKit reads a frame back in a timer of its own after this run, and waits
    // there for all it has been asked to draw, which for a batch's picture is 2 to 3 ms. Begun after that it is
    // there by the next frame, 4 ms later, which shows it with the quick ink it vouches for gone, and no frame of the
    // pen's waits for it. A picture that has waited for one frame, and any with a layout or a look to come, is drawn
    // first, as in other browsers.
    let afterAsked = false;
    function pictureWaits() {
        return byBrowser && !afterAsked && (vpip.on || pvid.shown) && !layoutQueued && !lookQueued && !!(stale || dirty || (batchInk && !begun));
    }
    function pictureAfter() {
        afterAsked = true;
        setTimeout(() => {
            afterAsked = false;
            pictureNow();
            if (quickOn()) quickSoon();
        }, 0);
    }
    function pictureNow() {
        framing = true;
        try {
            composeStale();
            if (present()) painted();
        } finally { framing = false; }
    }
    // light: only the pen moved on (the same state, no new stroke), which may wait for the next.
    function frameSoon(light) {
        if (framing) return;
        frameQueued = true;
        // Video PiP while this tab is hidden (behind the floating window, or another tab in front):
        // no animation frames, and Firefox Nightly 161 slows a hidden tab's timers to once a second,
        // a Worker's too (measured: the picture changed once a second, its ink up to a second late).
        // What the streams bring is still read at once, so the frame is drawn as soon as what asked
        // for it is done: one per network read at most, never one asked by a frame itself. The pen
        // only moving on draws once NOW_GAP at most (a sample can come every 4 ms); it is never the
        // last word, as the pen keeps sending while it is near, and leaving is a change of state.
        if (!light) nowHeavy = true;
        if (vpip.on && !nowAsked && !nowFraming && activeDocument().hidden) {
            nowAsked = true;
            Promise.resolve().then(() => {
                nowAsked = false;
                const now = performance.now();
                if (!nowHeavy && now - nowAt < NOW_GAP) return;  // (still queued: the next read draws it)
                nowAt = now;
                nowHeavy = false;
                nowFraming = true;
                try { frame(); } finally { nowFraming = false; }
            });
        }
        if (quickOn()) quickSoon();
        if (!rafAsked) {
            rafAsked = true;
            animationFrame(() => {
                rafAsked = false;
                if (vpip.on && quickOn()) quickRun();  // (the quick clock's frames, this its second)
                else frame();
            });
        }
        // (video PiP goes on while this tab is hidden: the ticker's frames then, every 16 ms; while
        // it shows, animation frames draw it as they draw the page, and the ticker only stands in for
        // them after two 60 Hz frames, or it drew a second frame between every two, each a capture)
        if (vpip.on && !tickAsked) {
            tickAsked = true;
            ticker.after(activeDocument().hidden ? 16 : 34, tick);
        }
    }
    function tick() {
        tickAsked = false;
        if (activeDocument().hidden || performance.now() - frameAt >= 30) { frame(); return; }
        if (frameQueued) {  // (animation frames come: one will draw it; the ticker waits behind it)
            tickAsked = true;
            ticker.after(34, tick);
        }
    }
    function frame() {
        if (!frameQueued) return;  // (the other clock came first)
        frameQueued = false;
        frameCount++;
        frameAt = performance.now();
        framing = true;
        try {
            if (layoutQueued) layout(layoutApprox);
            if (lookQueued) look();
            composeStale();
            if (present()) painted();
        } finally { framing = false; }
        if (penQueued) drawPen();
    }
    function layoutSoon(approx) {
        layoutQueued = true;
        layoutApprox = layoutApprox || !!approx;
        frameSoon();
    }
    function composeSoon(x, y, w, h) {
        const r = {x, y, w, h};
        stale = stale ? union(stale, r) : r;
        if (filming() && activeDocument().hidden) composeStale();
        else frameSoon();
    }
    function composeStale() {
        const s = stale;
        stale = null;
        if (s) compose(s.x, s.y, s.w, s.h);
    }

    // The controls: a rail in the page's side gutter, as Grimoire's panel is on the Kindle, with the
    // ones used most (Size, picture in picture, Monitor mode, Full screen, Record) and two sheets
    // that open beside it (View settings, Keys). At Fit it never covers the page; zoomed, at Fit
    // width or in Monitor mode it fades while the pointer and keyboard are elsewhere.
    function el(tag, cls, parent) {
        const e = document.createElement(tag);
        if (cls) e.className = cls;
        if (parent) parent.append(e);
        return e;
    }
    // A button doing act; one clicked with a pointer gives its focus back, so a later Space or Enter
    // (which live-keys.ini leaves unbound) cannot press it again. Sheet openers keep it (keep).
    function button(label, act, parent, cls, keep) {
        const b = el('button', cls, parent);
        b.type = 'button';
        b.textContent = label;
        b.addEventListener('click', e => {
            act(e);
            if (!keep && e && e.detail > 0 && b.blur) b.blur();
        });
        return b;
    }
    function switchRow(label, parent, on, act) {
        const b = button(label, () => act(b), parent, 'switch');
        b.setAttribute('role', 'switch');
        b.setAttribute('aria-checked', String(on));
        return b;
    }
    function sheet(id, label) {
        const s = el('section', 'sheet');
        s.id = id;
        s.hidden = true;
        s.setAttribute('role', 'group');
        s.setAttribute('aria-label', label);
        return s;
    }
    function group(parent, legend) {
        const f = el('fieldset', '', parent);
        el('legend', '', f).textContent = legend;
        return f;
    }
    const rail = el('nav', 'rail');
    rail.setAttribute('role', 'toolbar');
    rail.setAttribute('aria-orientation', 'vertical');
    rail.setAttribute('aria-label', words.controls);
    const bat = document.getElementById('live-bat');  // Grimoire's pixel bat (httpd.rs), first in the rail
    if (bat && bat.content) rail.append(bat.content.cloneNode(true));
    const stateIcon = el('span', 'state', rail);     // (cast, as the Kindle's Live view icon: lit while live)
    stateIcon.setAttribute('aria-hidden', 'true');
    const pill = el('span', 'pill', rail);           // (the words: a flag beside the rail while not live)
    pill.setAttribute('role', 'status');
    pill.setAttribute('aria-live', 'polite');
    const note = el('span', 'note', rail);           // (what picture in picture could not do: say)
    note.setAttribute('role', 'status');
    note.setAttribute('aria-live', 'polite');
    note.hidden = true;
    el('span', 'sep', rail).setAttribute('aria-hidden', 'true');
    const sizeSheet = sheet('live-size', words.size), settingsSheet = sheet('live-settings', words.settings);
    const keysPanel = sheet('live-keys', words.keys);
    keysPanel.classList.add('keys');
    // One sheet open at a time, beside the button that opened it (opener), its first control focused.
    // It closes with that button again, Escape (focus back on the button) or a press outside it.
    let openSheet = null, opener = null, narrow = false;  // (narrow: a window too narrow for the rail beside the page)
    function sheetButton(label, s, cls) {
        const b = button(label, () => toggleSheet(s, b), rail, cls, true);
        b.setAttribute('aria-controls', s.id);
        b.setAttribute('aria-expanded', 'false');
        return b;
    }
    function toggleSheet(s, from) {
        const was = openSheet;
        closeSheet(false);
        if (was === s) return;
        openSheet = s;
        opener = from;
        s.hidden = false;
        from.setAttribute('aria-expanded', 'true');
        placeSheet();
        const first = s.querySelector && s.querySelector('button:not([hidden]), input, select');
        if (first && first.focus) first.focus();
    }
    function closeSheet(refocus) {
        if (!openSheet) return;
        openSheet.hidden = true;
        opener.setAttribute('aria-expanded', 'false');
        if (refocus && opener.focus) opener.focus();
        openSheet = opener = null;
    }
    function placeSheet() {
        if (!openSheet || !opener.getBoundingClientRect) return;
        if (narrow) { openSheet.style.top = ''; return; }  // (a bottom sheet: live.css)
        const r = opener.getBoundingClientRect(), tall = openSheet.offsetHeight || 0;
        openSheet.style.top = Math.max(12, Math.min(r.top, (innerHeight || 0) - tall - 12)) + 'px';
    }
    const sizeButton = sheetButton(words.size, sizeSheet, 'ic ic-size');
    const tiers = pipTiers(window), tier = tiers[0] || '';
    const pipButton = button(tier === 'popout' ? words.pip : words.pictureInPicture, pip, rail, 'ic ic-pip');
    pipButton.setAttribute('aria-pressed', 'false');
    pipButton.title = pipButton.textContent;
    if (!tier) pipButton.hidden = true;
    const monitorButton = button(words.monitor, () => setMonitor(!monitor, true), rail, 'ic ic-mon');
    monitorButton.title = words.monitor;
    const fullButton = button(words.full, full, rail, 'ic ic-full');
    fullButton.title = words.full;
    const recordButton = button(words.record, record, rail, 'ic ic-rec');
    const canRecord = !!(window.MediaRecorder && film.captureStream) || !!(window.VideoEncoder && window.VideoFrame);
    if (!canRecord) recordButton.hidden = true;
    el('span', 'sep', rail).setAttribute('aria-hidden', 'true');
    const settingsButton = sheetButton(words.settings, settingsSheet, 'ic ic-set');
    settingsButton.title = words.settings;
    const keysButton = sheetButton(words.keys, keysPanel, 'ic ic-keys');
    keysButton.title = words.keys;
    const railButtons = [sizeButton, pipButton, monitorButton, fullButton, recordButton, settingsButton, keysButton];

    // Size: Fit, Fit width, the presets from 25% to 200% of the Kindle's pixels, and smaller and
    // larger by a preset; Ctrl or Cmd with the wheel, or a trackpad's pinch, in between too.
    const sizeHead = el('p', 'head', sizeSheet);
    el('span', '', sizeHead).textContent = words.size;
    const sizeShown = el('output', '', sizeHead);
    const modes = el('div', 'seg', sizeSheet);
    const fitChoice = button(words.fit, () => setSize({mode: 'fit'}), modes);
    const widthChoice = button(words.fitWidth, () => setSize({mode: 'width'}), modes);
    const presets = el('div', 'seg presets', sizeSheet);
    const presetButtons = ZOOMS.map(z => {
        const b = button(pct(z), () => setSize({mode: 'scale', k: z}), presets);
        if (z === 1) b.title = words.actual;
        return [b, z];
    });
    const steps = el('div', 'steps', sizeSheet);
    const smaller = button('−', () => zoomBy(-1), steps);
    smaller.setAttribute('aria-label', words.smaller);
    smaller.title = words.smaller + ' (-)';
    const larger = button('+', () => zoomBy(1), steps);
    larger.setAttribute('aria-label', words.larger);
    larger.title = words.larger + ' (+)';
    // A size as a percent, in the page's language ("48 %" in Spanish).
    function pct(k) {
        try {
            return new Intl.NumberFormat(document.documentElement.lang || undefined,
                {style: 'percent', maximumFractionDigits: 0}).format(k);
        } catch (e) { return Math.round(k * 100) + '%'; }
    }
    function sizeLabel() {
        const k = shownSize ? shownSize.k : size.mode === 'scale' ? size.k : 1, text = pct(k);
        const forced = monitor || !!popout.win;
        const name = forced || size.mode === 'fit' ? words.fit : size.mode === 'width' ? words.fitWidth : '';
        sizeButton.textContent = text;
        sizeButton.title = words.size + ': ' + (name ? name + ' (' + text + ')' : text);
        sizeButton.setAttribute('aria-label', sizeButton.title);
        sizeShown.textContent = text;
        fitChoice.setAttribute('aria-pressed', String(size.mode === 'fit'));
        widthChoice.setAttribute('aria-pressed', String(size.mode === 'width'));
        for (const [b, z] of presetButtons) b.setAttribute('aria-pressed', String(size.mode === 'scale' && Math.abs(size.k - z) < 1e-3));
        smaller.disabled = larger.disabled = forced;
    }

    // View settings: the picture, the pen, what shows over the page, the latency readout, and, where
    // the browser has no Document Picture-in-Picture, how to give it one.
    const pictureBox = group(settingsSheet, words.picture);
    // invertChoice, warmthChoice: null while the picture follows the Kindle's Invert colors and front
    // light warmth, else this page's own (invertChoice for this visit; warmthChoice kept, liveWarmth,
    // as this browser keeps it until the Kindle says: fetchLook). kindleWarmth: null on a Kindle
    // without warm light.
    let clear = false, recorder = null, chunks = [], kindleInvert = false, invertChoice = null;
    let kindleWarmth = null, warmthChoice = LOOK_WARMTH, light = [255, 255, 255];
    // table: the look as it stands (lookTable), which the view and video PiP's picture are drawn
    // in, tableLook, it as look() has it, and tableKey, it in words (a picture's key: the look its pixels are in); shownLook,
    // shownTable: the one shown (a recording's) is in, which catches up with it only once no slider
    // is held (shownCatchUp).
    const table = new Uint32Array(256), shownTable = new Uint32Array(256);
    let tableKey = '', tableLook = null, shownLook = null;
    try { warmthChoice = liveWarmth(localStorage.getItem('grimoire.live.warmth')); } catch (e) { /* private browsing: the default */ }
    const invertSwitch = switchRow(words.invert, pictureBox, false, () => {
        const want = !inverted();
        invertChoice = want === kindleInvert ? null : want;  // (back to the Kindle's: following it again)
        look();
    });
    // The sliders. A step only takes the value and asks for a frame, whose look() draws the picture
    // once however many steps came, at the size it shows at and from the levels kept for it (#616:
    // no read of the screen's pixels; a recording's catches up once it is let go). held: the slider
    // a pointer is dragging, whose value nothing else sets until it is let
    // go (a state frame meanwhile changes what the Kindle has, never the thumb); let go, the value is
    // kept (keepLook), a warmth that is the front light's too as the level chosen: only "As on the
    // Kindle" follows the front light.
    let held = null, lookQueued = false;
    function slider(label, min, max, step, take) {
        const row = el('label', 'slider', pictureBox);
        const s = document.createElement('input');
        s.type = 'range';
        s.min = String(min);
        s.max = String(max);
        s.step = String(step);
        s.addEventListener('pointerdown', () => { held = s; });
        s.addEventListener('input', () => {
            take(Number(s.value));
            lookSoon();
        });
        s.addEventListener('change', () => letGo(s));
        row.append(label, s);
        return s;
    }
    function letGo(s) {
        held = null;
        lookSoon();
        keepLook(s === warmthSlider ? 'warmth' : 'brightness');
    }
    for (const type of ['pointerup', 'pointercancel']) document.addEventListener(type, () => { if (held) letGo(held); });
    const warmthSlider = slider(words.warmth, 0, WARMEST, 1, v => { warmthChoice = v; });
    const followButton = button(words.follow, () => {
        invertChoice = warmthChoice = null;
        look();
        keepLook('warmth');
    }, pictureBox, 'follow');
    const brightSlider = slider(words.brightness, BRIGHT_MIN, 100, BRIGHT_STEP, v => { bright = liveBrightness(v); });
    // The look kept (#604). This browser keeps it at once (localStorage); the Kindle (POST
    // /live/look, its X-Grimoire-Look header: "warmth=follow", "brightness=60") once the choice has
    // rested KEEP_MS, so a drag sends nothing until it is let go and a run of key presses sends one.
    // Only what was chosen here goes (unkept: not taken by the Kindle yet), so a page that has not
    // seen another viewer's newer warmth never puts its own back with a brightness; what the Kindle
    // did not take (asleep, out of reach) goes at the next connection. GET /live/look at each
    // connection (run) gives this page the newest kept, but for what it has not got to the Kindle
    // yet or a pointer holds; keeps: the Kindle answered it (an older Grimoire has no /live/look:
    // the look is this browser's then).
    const KEEP_MS = 400;
    let keeps = false, keepTimer = null;
    const unkept = new Set();
    function lookWord(k) {
        return k === 'warmth' ? (warmthChoice === null ? 'follow' : String(warmthChoice)) : String(bright);
    }
    function keepLook(k) {
        try { localStorage.setItem('grimoire.live.' + k, lookWord(k)); } catch (e) { /* this visit only */ }
        if (!keeps) return;
        unkept.add(k);
        clearTimeout(keepTimer);
        keepTimer = setTimeout(sendLook, KEEP_MS);
    }
    async function sendLook() {
        keepTimer = null;
        const sent = [...unkept].map(k => [k, lookWord(k)]);
        if (!sent.length) return;
        try {
            const r = await fetch('/live/look', {method: 'POST', cache: 'no-store', credentials: 'same-origin',
                headers: {'X-Grimoire-Look': sent.map(([k, v]) => k + '=' + v).join(',')}});
            if (!r.ok) return;
        } catch (e) { return; /* sent again at the next connection */ }
        for (const [k, v] of sent) if (lookWord(k) === v) unkept.delete(k);  // (chosen again since: its own send follows)
    }
    async function fetchLook() {
        let kept;
        try {
            const r = await fetch('/live/look', {cache: 'no-store', credentials: 'same-origin'});
            if (!r.ok || !r.json) return;
            kept = await r.json();
        } catch (e) { return; /* an older Grimoire, or out of reach: the look stays as it is */ }
        if (!kept || typeof kept !== 'object') return;
        keeps = true;
        if (unkept.size && keepTimer === null) sendLook();
        const w = liveWarmth(kept.warmth), b = liveBrightness(kept.brightness);
        let changed = false;
        if (!unkept.has('warmth') && held !== warmthSlider && w !== warmthChoice) { warmthChoice = w; changed = true; }
        if (!unkept.has('brightness') && held !== brightSlider && b !== bright) { bright = b; changed = true; }
        if (changed) look();
    }
    const clearButton = switchRow(words.clear, pictureBox, false, () => {
        clear = !clear;
        clearButton.setAttribute('aria-checked', String(clear));
        bodies(b => b.classList.toggle('clear', clear));
        look();
    });
    const penBox = group(settingsSheet, words.penGroup);
    const penSwitch = switchRow(words.pen, penBox, true, () => {
        showPen = !showPen;
        penSwitch.setAttribute('aria-checked', showPen ? 'true' : 'false');
        movePen(pen, penReal);
    });
    // The dot's color (a few presets and any other) and size, remembered in this browser.
    const dotBox = el('div', 'dot', penBox);
    dotBox.setAttribute('role', 'group');
    dotBox.setAttribute('aria-label', words.dotColor);
    const swatches = DOT_COLORS.map((c, i) => {
        const b = button('', () => setDot(c, DOT.size), dotBox, 'swatch');
        b.style.background = c;  // (inline: no pressed button's colors cover it)
        b.title = [words.dotRed, words.dotBlue, words.dotGreen, words.dotOrange, words.dotPurple][i] || c;
        b.setAttribute('aria-label', b.title);
        return b;
    });
    const dotPicker = el('input', '', dotBox);
    dotPicker.type = 'color';
    dotPicker.title = words.dotCustom;
    dotPicker.setAttribute('aria-label', words.dotCustom);
    dotPicker.addEventListener('input', () => setDot(dotPicker.value, DOT.size));
    const dotSizes = el('select', '', dotBox);
    dotSizes.title = words.dotSize;
    dotSizes.setAttribute('aria-label', words.dotSize);
    for (const [v, label] of [['small', words.small], ['medium', words.medium], ['large', words.large]]) {
        const o = el('option', '', dotSizes);
        o.value = v;
        o.textContent = label;
    }
    dotSizes.addEventListener('change', () => setDot(DOT.color, dotSizes.value));
    function setDot(color, size) {
        DOT.color = dotColor(color);
        DOT.size = dotSize(size);
        try {
            localStorage.setItem('grimoire.dot.color', DOT.color);
            localStorage.setItem('grimoire.dot.size', DOT.size);
        } catch (e) { /* private browsing: for this visit only */ }
        swatches.forEach((b, i) => b.setAttribute('aria-pressed', String(DOT_COLORS[i] === DOT.color)));
        dotPicker.value = DOT.color;
        dotSizes.value = DOT.size;
        movePen(pen, penReal);
    }
    // The toolbar and the clock and battery corner, each shown over the page or not.
    const overBox = group(settingsSheet, words.overPage);
    const layerSwitches = [words.toolbar, words.statusCorner].map((label, i) => switchRow(label, overBox, layerOn[i], b => {
        layerOn[i] = !layerOn[i];
        b.setAttribute('aria-checked', String(layerOn[i]));
        try { localStorage.setItem(i ? 'grimoire.layer.status' : 'grimoire.layer.toolbar', layerOn[i] ? '1' : '0'); } catch (e) {}
        const l = layers[i];
        if (l.w) composeSoon(l.x, l.y, l.w, l.h);
        penSoon();  // (the quick ink keeps off the toolbar only while it shows)
    }));
    const debugBox = group(settingsSheet, words.diagnostics);
    const debugButton = switchRow(words.latency, debugBox, false, () => {
        debug = !debug;
        latency.hidden = !debug;
        debugButton.setAttribute('aria-checked', String(debug));
        if (debug) syncClock();
    });
    // How far past its newest sample the pen's line is drawn (Playout.reach), kept in this browser.
    const aheadRow = el('label', '', latency);
    aheadRow.append(words.ahead);
    const aheadChoice = el('select', '', aheadRow);
    for (const ms of REACHES) {
        const o = el('option', '', aheadChoice);
        o.value = String(ms);
        o.textContent = ms + ' ms';
    }
    aheadChoice.value = String(playout.reach);
    aheadChoice.addEventListener('change', () => {
        playout.reach = liveReach(aheadChoice.value);
        try { localStorage.setItem('grimoire.live.ahead', String(playout.reach)); } catch (e) { /* this visit only */ }
        penSoon();
    });
    // How to make this page secure for Document Picture-in-Picture (which browsers give a secure
    // page only: https, or one the browser is told to trust): only where it is missing.
    if (tier !== 'document') {
        const help = group(settingsSheet, words.pictureInPicture);
        help.classList.add('help');
        const loc = typeof location !== 'undefined' ? location : {};
        for (const text of [words.pipHelp, words.pipFirefoxHelp.replace('%s', String(loc.hostname || '')),
            words.pipChromeHelp.replace('%s', String(loc.origin || '')), words.pipSafariHelp])
            el('p', '', help).textContent = text;
    }
    // The quick ink is drawn only over the picture of the ink epoch it is in (penEpoch, tileInk).
    function drawable() { return penEpoch !== 0 && penEpoch === tileInk; }
    // The samples' pen over any picture of the same size (penW x penH, the pen stream's hello's): a
    // page turned keeps it, a turn of the screen takes it away until both streams are turned.
    function dotShown() { return penEpoch !== 0 && tileInk !== 0 && penW === raw.width && penH === raw.height; }
    // A w x h canvas for FastInk.draw's see-through runs (made at the first need).
    function inkScratch(w, h) {
        if (!layer) {
            const canvas = document.createElement('canvas');
            layer = {canvas, ctx: canvas.getContext('2d')};
        }
        if (layer.canvas.width !== w || layer.canvas.height !== h) {
            layer.canvas.width = w;
            layer.canvas.height = h;
        }
        return layer;
    }
    // Monitor mode fits the page (the size chosen comes back after it) and fades the rail.
    function setMonitor(on, gesture) {
        monitor = on; showPen = true;
        penSwitch.setAttribute('aria-checked', 'true');
        document.body.classList.toggle('monitor', on);
        monitorButton.setAttribute('aria-pressed', String(on));
        try { localStorage.setItem('grimoire.monitor', on ? '1' : '0'); } catch (e) {}
        if (gesture && on && !document.fullscreenElement && document.documentElement.requestFullscreen)
            document.documentElement.requestFullscreen().catch(() => {});
        if (gesture && !on && document.fullscreenElement && document.exitFullscreen)
            document.exitFullscreen().catch(() => {});
        layout();
        pvidCheck();
    }
    // The latency readout's clock, measured again every 30 s while it shows: when a request left and when
    // its answer began, by the browser's own record of it (requestTimes), where it keeps one. From fetch
    // to answer, as before (#635), the connection made first is in it, all on the way there, and the ages
    // came out too high by about half of that. A newer call takes over from one under way: two at once
    // could take each other's times.
    let syncs = 0, syncing = false;
    async function syncClock() {
        const mine = ++syncs, answers = [];
        for (let i = 0; debug && mine === syncs && i < 8; i++) {
            try {
                // (the browser keeps 250 records and then no more: each request of the page's makes one)
                if (performance.clearResourceTimings) performance.clearResourceTimings();
                const start = performance.now();
                const r = await fetch('/live/time', {cache: 'no-store', credentials: 'same-origin'});
                const data = await r.json(), end = performance.now();
                const own = () => performance.getEntriesByType ? requestTimes(performance.getEntriesByType('resource'), '/live/time', start, end) : [start, end];
                let times = own();
                if (!times) {  // (the record may come a task after the answer)
                    await new Promise(wake => setTimeout(wake, 0));
                    times = own() || [start, end];
                }
                if (r.ok && Number.isInteger(data.ms)) answers.push([times[0], times[1], data.ms]);
            } catch (e) { /* try the next request */ }
        }
        if (mine === syncs) ages.round(answers);
        if (debug && mine === syncs && !syncing) {
            syncing = true;
            later(30000, () => { syncing = false; if (debug) syncClock(); });
        }
    }
    // The picture shows again: its page (doc: one that says so) was behind another window or tab, where nothing is
    // drawn, or it came from one that was (a covered pop-out closed: the page it comes back to says nothing). What the
    // pen did meanwhile waited for that and not on its way, so it counts in no age (PaintAges.add). A floating video
    // goes on meanwhile, and its ages with it.
    function inSight(doc = activeDocument()) {
        if (doc !== activeDocument()) return;
        const was = unseen;
        unseen = doc.hidden;
        if (was && !unseen && !vpip.on) ages.seen = performance.now();
        canvasCheck();
    }
    function showAges() {
        if (!debug) return;
        const fmt = list => { const s = ages.stats(list); return s ? s.map(x => x.toFixed(1)).join(' / ') + ' ms' : '...'; };
        // (a play sign after the pen's age while the pen's video covers the page, and is what it counts)
        meter.textContent = words.sampleAge + ': ' + fmt(ages.samples) + (pvid.shown ? ' \u25b6\ufe0e' : '') + ' | ' + words.tileAge + ': ' + fmt(ages.tiles) +
            ' | ' + words.stats + ' | ' + words.playout + ': ' + (fastConnected ? playout.held().toFixed(1) + ' ms' : '...') +
            ' | ' + words.clockError + ': ' + (ages.best < Infinity ? (ages.best / 2).toFixed(1) + ' ms' : '...');
    }
    recordLabel();
    const keysHint = el('p', '', keysPanel);
    keysHint.textContent = words.keysHint;
    const keysList = el('dl', '', keysPanel);
    const keysMessage = el('p', '', keysPanel);
    keysMessage.setAttribute('role', 'status');
    const keyboard = new LiveKeyboard([], async event => {
        const r = await fetch('/live/key', {method: 'POST', credentials: 'same-origin', cache: 'no-store',
            headers: {'X-Grimoire-Key': event.join(',')}});
        if (!r.ok) throw Error('key refused');
    }, () => { keysMessage.textContent = words.keysError; });
    async function loadKeys() {
        try {
            const r = await fetch('/live/keys', {credentials: 'same-origin', cache: 'no-store'});
            if (!r.ok) throw Error('keys unavailable');
            const bindings = await r.json();
            keyboard.bindings = bindings;
            for (const b of bindings) {
                const key = document.createElement('dt'), label = document.createElement('dd');
                key.textContent = (b.mods & 1 ? 'Ctrl+' : '') + (b.mods & 2 ? 'Shift+' : '') +
                    (b.mods & 4 ? 'Alt+' : '') + (b.mods & 8 ? 'Meta+' : '') + b.key;
                label.textContent = b.label;
                keysList.append(key, label);
            }
            keysMessage.textContent = bindings.length ? '' : words.keysEmpty;
        } catch (e) { keysMessage.textContent = words.keysError; }
    }
    loadKeys();
    // A held eraser's lease renewed every 500 ms (the Kindle's lasts 1500) while one is held, on
    // the ticker, so a hidden tab (the pop-out in front of it) keeps it.
    let renewing = false;
    function renewSoon() {
        if (renewing || !keyboard.holding()) return;
        renewing = true;
        ticker.after(500, () => {
            renewing = false;
            keyboard.renew();
            renewSoon();
        });
    }
    addEventListener('keyup', e => keyboard.up(e));
    addEventListener('blur', () => keyboard.release());
    addEventListener('pagehide', () => keyboard.release());
    document.addEventListener('visibilitychange', () => {
        if (activeDocument().hidden) keyboard.release();
        if (document.hidden && filming()) composeStale();  // (a recording goes on: what waited for a frame)
        inSight(document);
        pvidCheck();
    });
    function handleKeyDown(e) {
        if (e.key === 'Escape' && openSheet && !e.defaultPrevented) {  // (focus anywhere: a click gave it back)
            if (e.preventDefault) e.preventDefault();
            closeSheet(true);
            return;
        }
        if (keyboard.down(e)) { renewSoon(); return; }
        if (e.repeat || e.isComposing || keyEditing(e.target) || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
        if (e.key === 'm' || e.key === 'M') setMonitor(!monitor, true);
        else if (e.key === 'f' || e.key === 'F') full();
        else if (e.key === '+' || e.key === '=') zoomBy(1);  // (after live-keys.ini, whose bindings win)
        else if (e.key === '-') zoomBy(-1);
        else if (e.key === '0') setSize({mode: 'fit'});
    }
    addEventListener('keydown', handleKeyDown);
    // In the rail, Up and Down (and Home, End) move between its buttons and never reach the Kindle;
    // Escape closes a sheet.
    host.addEventListener('keydown', e => {
        if (e.key === 'Escape' && openSheet) {
            e.preventDefault();
            closeSheet(true);
            return;
        }
        const list = railButtons.filter(b => !b.hidden), i = list.indexOf(e.target), n = list.length;
        if (i < 0) return;
        const back = e.key === 'ArrowUp' || (narrow && e.key === 'ArrowLeft');
        const on = e.key === 'ArrowDown' || (narrow && e.key === 'ArrowRight');
        const j = back ? (i + n - 1) % n : on ? (i + 1) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1;
        if (j < 0) return;
        e.preventDefault();
        list[j].focus();
    });
    document.addEventListener('pointerdown', e => {
        if (openSheet && !openSheet.contains(e.target) && !opener.contains(e.target)) closeSheet(false);
    });
    // The rail fades when it could cover the page (zoomed, Fit width, Monitor mode, a narrow window)
    // and nothing has moved for 2.5 s; never while not live, with a sheet open, with the pointer or
    // focus on it, or with the picture in another window (there is nothing here to cover). The check rides one 500 ms interval; a move only notes the time.
    let lastActivity = performance.now(), railHover = false, railFocus = false, idle = false, live = false;
    function awake() {
        lastActivity = performance.now();
        if (idle) setIdle(false);
    }
    function setIdle(on) {
        idle = on;
        document.body.classList.toggle('chrome-idle', on);
    }
    document.addEventListener('pointermove', awake);
    document.addEventListener('pointerdown', awake);
    rail.addEventListener('pointerenter', () => { railHover = true; awake(); });
    rail.addEventListener('pointerleave', () => { railHover = false; awake(); });
    rail.addEventListener('focusin', () => { railFocus = true; awake(); });
    rail.addEventListener('focusout', () => { railFocus = false; awake(); });
    setInterval(() => {
        const want = live && !openSheet && !railHover && !railFocus && !popout.win && !vpip.on && note.hidden &&
            (monitor || narrow || size.mode !== 'fit') && performance.now() - lastActivity > 2500;
        if (want !== idle) setIdle(want);
        hush();
        decoderCheck();
        canvasCheck();
    }, 500);
    // A stream gone quiet (#616). The Kindle sends a ping after 15 s with nothing else to send
    // (rust/src/live.rs), so a stream that has brought nothing for SILENT_MS is gone, though the
    // browser may not know it for minutes (a Kindle dropped from Wi-Fi, or one that gave up on this
    // browser while its tab was held back): it is ended here, and run() or runFast() connects again,
    // the new stream's hello drawing the whole screen fresh. Not while the Kindle says it is asleep:
    // asleep, it may send nothing until it wakes. listening: each stream being read ({heard, end}),
    // the check riding the interval above.
    const SILENT_MS = 40000;
    const listening = new Set();
    let asleep = false, kindleState = 0;  // (kindleState: the last state frame's)
    // A stream asked for (ctl: its fetch's AbortController, where the browser has one), from before
    // its answer comes; reader: its body's, once it has come.
    function listen(ctl) {
        const l = {heard: performance.now(), reader: null, end() {
            listening.delete(l);
            if (ctl) try { ctl.abort(); } catch (e) { /* ended */ }
            if (l.reader) try { const c = l.reader.cancel(); if (c && c.catch) c.catch(() => {}); } catch (e) { /* ended */ }
        }};
        listening.add(l);
        return l;
    }
    function controller() { return typeof AbortController === 'function' ? new AbortController() : null; }
    function hush() {
        const now = performance.now();
        for (const l of listening) if (!asleep && now - l.heard > SILENT_MS) l.end();
    }

    addEventListener('resize', () => { layoutSoon(true); placeSheet(); });
    addEventListener('fullscreenchange', () => layoutSoon());
    // Ctrl or Cmd with the wheel, and a trackpad's pinch (which comes as that in Chrome and Firefox,
    // and as gesture events in Safari), size the picture about the pointer: a CSS scale while the
    // gesture lasts, the exact picture 150 ms after its last event.
    let gesture = null, gestureTimer = 0, safariScale = 1;
    function zoomGesture(f, cx, cy) {
        if (monitor || popout.win || !shownSize) return;
        if (!gesture) gesture = {k: shownSize.k, f: 1, before: view.getBoundingClientRect()};
        gesture.f = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, gesture.k * gesture.f * f)) / gesture.k;
        gesture.cx = cx;
        gesture.cy = cy;
        const b = gesture.before;
        stage.style.transformOrigin = (cx - b.left) + 'px ' + (cy - b.top) + 'px';
        stage.style.transform = 'scale(' + gesture.f + ')';
        pvidCheck();
        clearTimeout(gestureTimer);
        gestureTimer = setTimeout(endGesture, 150);
    }
    function endGesture() {
        const g = gesture;
        gesture = null;
        stage.style.transform = stage.style.transformOrigin = '';
        if (g) setSize({mode: 'scale', k: g.k * g.f}, g.cx, g.cy);
    }
    viewport.addEventListener('wheel', e => {
        if (!(e.ctrlKey || e.metaKey)) return;
        e.preventDefault();
        zoomGesture(Math.exp(-e.deltaY * (e.deltaMode === 1 ? 0.05 : 0.01)), e.clientX, e.clientY);
    }, {passive: false});
    viewport.addEventListener('gesturestart', e => { e.preventDefault(); safariScale = 1; });
    viewport.addEventListener('gesturechange', e => {
        e.preventDefault();
        zoomGesture(e.scale / safariScale, e.clientX, e.clientY);
        safariScale = e.scale;
    });
    viewport.addEventListener('gestureend', e => e.preventDefault());
    // A picture larger than its room is dragged with the mouse to see the rest (and scrolls).
    let pan = null;
    viewport.addEventListener('pointerdown', e => {
        if (e.button !== 0 || e.pointerType !== 'mouse' || !viewport.classList.contains('pannable')) return;
        pan = {x: e.clientX, y: e.clientY, left: viewport.scrollLeft, top: viewport.scrollTop};
        if (viewport.setPointerCapture) viewport.setPointerCapture(e.pointerId);
        viewport.classList.add('panning');
        e.preventDefault();
    });
    viewport.addEventListener('pointermove', e => {
        if (!pan) return;
        viewport.scrollLeft = pan.left - (e.clientX - pan.x);
        viewport.scrollTop = pan.top - (e.clientY - pan.y);
    });
    for (const type of ['pointerup', 'pointercancel']) viewport.addEventListener(type, () => {
        pan = null;
        viewport.classList.remove('panning');
    });
    // A size chosen: remembered, laid out at once, the point at (cx, cy) kept where it was.
    function setSize(next, cx, cy) {
        size = next;
        try { localStorage.setItem('grimoire.live.size', sizeValue(size)); } catch (e) { /* this visit only */ }
        if (monitor || popout.win || !raw.width) { sizeLabel(); return; }
        const before = view.getBoundingClientRect ? view.getBoundingClientRect() : null;
        layout();
        if (before && cx !== undefined) {
            const d = anchorScroll(before, view.getBoundingClientRect(), cx, cy);
            viewport.scrollLeft += d.dx;
            viewport.scrollTop += d.dy;
        }
    }
    // Smaller or larger by a preset, about the middle of the room.
    function zoomBy(dir) {
        if (monitor || popout.win) return;
        const r = viewport.getBoundingClientRect ? viewport.getBoundingClientRect() : null;
        const k = shownSize ? shownSize.k : size.mode === 'scale' ? size.k : 1;
        setSize({mode: 'scale', k: zoomStep(k, dir)}, r ? r.left + r.width / 2 : undefined, r ? r.top + r.height / 2 : 0);
    }

    function inverted() { return invertChoice === null ? kindleInvert : invertChoice; }
    function warmth() { return warmthChoice === null ? (kindleWarmth || 0) : warmthChoice; }
    // The Invert switch and the Warmth and Brightness sliders as they stand, "As on the Kindle" only
    // while the picture does not follow the Kindle's Invert colors or front light, the page (black
    // while inverted) and the picture: where it shows (the view, or video PiP's) at once, from the
    // levels kept for it, and a recording's once no slider is held.
    function look() {
        lookQueued = false;
        const on = inverted();
        invertSwitch.setAttribute('aria-checked', on ? 'true' : 'false');
        showSlider(warmthSlider, warmth());
        showSlider(brightSlider, bright);
        brightSlider.setAttribute('aria-valuetext', pct(bright / 100));
        followButton.hidden = (invertChoice === null || invertChoice === kindleInvert) && warmthChoice === null;
        light = pictureLight(warmth(), bright);
        bodies(b => {
            b.classList.toggle('inverted', on);
            b.style.setProperty('--light', 'rgb(' + light.join(',') + ')');
        });
        tableLook = {invert: on, clear, light};
        lookTable(tableLook, table);
        tableKey = [on, clear, light].join();
        if (!vpip.on) {
            if (picLook(viewPic) && pvid.live) {
                pvid.sent.length = 0;  // (frames of the look before: none of them brings the video up)
                quickSoon();
            }
            pvidCheck();
        } else if (picLook(vpip.pic)) {
            vpip.whole = true;
            penSoon();
        }
        shownCatchUp();
    }
    // A slider at v, unless a pointer holds it (what it is dragged to stands) or it is there already.
    function showSlider(s, v) {
        if (s !== held && s.value !== String(v)) s.value = String(v);
    }
    // look() at the next frame (the sliders' steps).
    function lookSoon() {
        lookQueued = true;
        frameSoon();
    }
    function status(text, on) {
        pill.textContent = text;
        pill.classList.toggle('on', !!on);
        rail.classList.toggle('live', !!on);
        live = !!on;
        if (!live && idle) setIdle(false);
    }
    // The picture's size in its room: the viewport's, less its padding (none in Monitor mode, the
    // rail's gutter beside a fitted page), or the whole of a pop-out's or PiP window's. The canvases
    // are made again only when their size changes (which clears them); while a resize lasts
    // (approx) they keep their pixels, which the browser scales to the new size at once, and the
    // exact picture follows 150 ms after the last (before 2.5 the browser scaled shown into new
    // canvases at each step, a read of the screen's every pixel).
    // (settle: the last resize's exact picture; a timer of another window's cannot be cleared from
    // this one, so a newer resize makes an older one's timer do nothing instead.)
    let settle = 0, laidRatio = 1;  // (laidRatio: the pixel ratio of the last layout)
    function layout(approx) {
        layoutQueued = layoutApprox = false;
        const away = !!popout.win, win = activeWindow();
        narrow = (innerWidth || 1000) <= 560;  // (the rail stays in this tab, wherever the picture is)
        const fitted = monitor || away ? {mode: 'fit'} : size;
        const gutter = !away && !monitor && fitted.mode === 'fit';
        document.body.classList.toggle('live-rail', gutter);
        const pad = monitor ? [0, 0, 0, 0] : [16, 16, gutter && narrow ? 76 : 16, gutter && !narrow ? 76 : 16];
        viewport.style.padding = pad.map(v => v + 'px').join(' ');
        fullButton.setAttribute('aria-pressed', String(!!document.fullscreenElement));
        if (!raw.width) { sizeLabel(); return; }
        const ratio = laidRatio = win.devicePixelRatio || 1;
        const room = away ? win.innerWidth : viewport.clientWidth - pad[1] - pad[3];
        const tall = away ? win.innerHeight : (viewport.clientHeight || innerHeight) - pad[0] - pad[2];
        const vs = viewSize(fitted, Math.max(1, room || 1), Math.max(1, tall || 1), raw.width, raw.height, ratio);
        const was = shownSize;
        shownSize = vs;
        sizeLabel();
        viewport.classList.toggle('pannable', !away && (vs.cssW > room + 0.5 || vs.cssH > tall + 0.5));
        if (was && was.cssW === vs.cssW && was.cssH === vs.cssH && view.width === vs.w && view.height === vs.h) return;
        if (pvid.live) pvidHide();  // (until a frame of the new size shows)
        view.style.width = vs.cssW + 'px';
        view.style.height = vs.cssH + 'px';
        view.classList.toggle('up', vs.up);
        inkLayer.classList.toggle('up', vs.up);
        const resized = view.width !== vs.w || view.height !== vs.h;
        // (kept while the resize lasts, scaled by the browser, where the picture is in the view and
        // smaller than the screen; at the screen's own size the exact picture costs a copy at once)
        const keep = resized && approx && !vpip.on && view.width > 0 && vs.w < raw.width;
        if (resized && !keep) {
            view.width = penLayer.width = inkLayer.width = vs.w;  // (which clears them)
            view.height = penLayer.height = inkLayer.height = vs.h;
        }
        penLayer.style.left = view.offsetLeft + 'px';
        penLayer.style.top = view.offsetTop + 'px';
        penLayer.style.width = vs.cssW + 'px';
        penLayer.style.height = vs.cssH + 'px';
        inkLayer.style.cssText = penLayer.style.cssText;
        if (pvid.video) pvid.video.style.cssText = penLayer.style.cssText;
        // (canvases that keep their pixels, as at a chosen size on a display of another pixel ratio, have the
        // last dot still: the video would hide it, and leave it on the page as it goes)
        if (penVideo && penShown && (!resized || keep)) penCtx.clearRect(penShown.x, penShown.y, penShown.w, penShown.h);
        penShown = null;
        penSoon();
        if (!resized || vpip.on) return;  // (only the browser's enlargement changed; or the view is off, until vpipOff)
        if (keep) {
            const mine = ++settle;
            later(150, () => { if (mine === settle) layoutSoon(); });
        } else {
            settle++;
            presentSoon(0, 0, raw.width, raw.height);
        }
    }
    function penSoon(light) {
        penQueued = true;
        frameSoon(light);
    }
    // The pen's way on from its newest sample, for the draw at time until (FastInk.guess): asked by each place
    // that draws the quick ink, just before it does. None where the choice is 0, while the Kindle shows no
    // page (kindleState), or in a hidden tab.
    function guessAt(until, now) {
        return ink.guess(playout.reach > 0 && kindleState === 0 && !activeDocument().hidden ? until : undefined, now);
    }
    // The quick ink and the dot as far as the playout has reached (until), and again at the next frame
    // while samples are still to play or, for a moment, awaited (Playout.waiting). A sample's age counts as it shows. On the page, on inkLayer
    // and penLayer over view; in video PiP, on its film over its picture, sent as one video frame.
    // In a hidden tab's video PiP the frames come only as the samples do (frameSoon), so there is
    // nothing to pace and nothing to come back for: all that has come is drawn (until undefined),
    // the dot where the newest sample is, and the playout's clock goes on from there when the tab shows.
    // While the pen's video covers the page a sample shows there first, and its age counts there; the
    // canvases under it are drawn for when it goes, which the playout's clock is told (null).
    function drawPen() {
        penQueued = false;
        const now = performance.now(), hidden = vpip.on && activeDocument().hidden;
        if (hidden) playout.all();
        const until = fastConnected && !hidden ? playout.clock(now, vpip.on ? 'pip' : pvid.shown ? null : 'page') : undefined;
        if (!pvid.shown) sampleAges(until, now);
        showAges();
        const guess = guessAt(until, now);
        if (fastConnected) {
            const at = !dotShown() ? null : until === undefined ? ink.pen : ink.penAt(until), next = at && guess || at;
            if (samePen(at, penReal)) pen = next;
            else placePen(next, at);
            if (ink.pending(until) || guess || (!hidden && playout.waiting(now))) penSoon();
        }
        if (!raw.width) return;
        if (vpip.on) {
            if (vpip.refit && vpip.win) vpipFit(vpip.win.width, vpip.win.height);
            vpip.refit = false;
            vpipDraw(until);
            return;
        }
        const inkLook = {invert: inverted(), clear, light, exclude: layerOn[0]};
        inkCtx.clearRect(0, 0, inkLayer.width, inkLayer.height);
        if (drawable()) ink.draw(inkCtx, view.width / raw.width, inkLook, inkScratch(inkLayer.width, inkLayer.height), until);
        if (penShown) penCtx.clearRect(penShown.x, penShown.y, penShown.w, penShown.h);
        const u = shownSize ? view.width / shownSize.cssW : activeWindow().devicePixelRatio || 1;
        const m = showPen ? penMark(pen, view.width / raw.width, u) : null;
        penShown = m && m.box;
        if (m) drawMark(penCtx, m);
        if (pvid.live) quickSoon();  // (its video is as far as this frame, or draws)
    }
    // The samples the playout has reached at until show now: their ages, once each.
    function sampleAges(until, now) {
        let i = 0;
        while (i < paintSamples.length && !(until < paintSamples[i].t)) i++;
        if (debug) for (const s of paintSamples.slice(0, i)) ages.add(ages.samples, now, s.ms);
        paintSamples.splice(0, i);
    }
    // Video PiP's frame: its picture, the quick ink and the dot laid in out, sent as one frame.
    // On the quick clock none is sent twice (videoStill); a hidden tab's are as in any other browser.
    function vpipDraw(until) {
        const at = until === undefined ? penReal : pen;  // (the first: a frame of its own, or a hidden tab's: no guess)
        const c = vpip.outCtx, still = penVideo && videoStill(vpip, until, at);
        if (still && !activeDocument().hidden) return;
        if (videoDraw(vpip, c, until, at)) {
            if (vpip.frame) vpip.frame();
        }
    }
    // A video's canvas (t: vpip, or pvid, the pen's; c its context) drawn: the picture, the quick ink
    // as far as until and the dot at `at`. Only what changed is drawn again: where the last frame laid
    // the quick ink and the dot (over), what of the picture changed since (changed, videoChanged)
    // and where they go now; all of it after a refit, a new look or a new window (whole). At a large
    // PiP window out has millions of pixels; while every frame drew them all (before 2.0.0-beta.2)
    // the owner measured the pen 15 to 23 ms later there than on the page, more the larger the
    // window. false: nothing changed, so there is no frame to send.
    function videoDraw(t, c, until, at) {
        const w = t.out.width, h = t.out.height, k = w / raw.width;
        const inkBox = drawable() ? ink.box(k, until) : null;
        const m = showPen ? penMark(at, k, t.unit) : null;
        const over = [inkBox, m && m.box].reduce((a, b) => !b ? a : a ? union(a, b) : b, null);
        let box = t.whole ? {x: 0, y: 0, w, h} : [t.over, t.changed, over].reduce((a, b) => !b ? a : a ? union(a, b) : b, null);
        t.whole = false;
        t.changed = null;
        t.over = over;
        if (box) {
            const x0 = Math.max(0, box.x), y0 = Math.max(0, box.y);
            const x1 = Math.min(w, box.x + box.w), y1 = Math.min(h, box.y + box.h);
            box = x1 > x0 && y1 > y0 ? {x: x0, y: y0, w: x1 - x0, h: y1 - y0} : null;
        }
        if (!box) return false;
        c.save();
        c.beginPath();
        c.rect(box.x, box.y, box.w, box.h);
        c.clip();
        if (t.base) {
            c.fillStyle = 'rgb(' + (inverted() ? [0, 0, 0] : light).join(',') + ')';  // (a video has no transparency)
            c.fillRect(box.x, box.y, box.w, box.h);
            c.drawImage(t.base, box.x, box.y, box.w, box.h, box.x, box.y, box.w, box.h);
            if (t.scratch.width !== w || t.scratch.height !== h) { t.scratch.width = w; t.scratch.height = h; }
        } else if (t.pic.img) c.putImageData(t.pic.img, 0, 0, box.x, box.y, box.w, box.h);  // (the view's own pixels, kept in memory; opaque)
        else c.drawImage(t.pic.done.canvas, box.x, box.y, box.w, box.h, box.x, box.y, box.w, box.h);
        if (inkBox) ink.draw(c, k, {invert: inverted(), clear, light, exclude: layerOn[0]},
            t.layer || {canvas: t.scratch, ctx: t.scratchCtx}, until);
        if (m) drawMark(c, m);
        c.restore();
        return true;
    }
    // Whether t's frame now would be its last one again (a pen that hovers still, a sample that adds
    // nothing): each frame sent is read back whole, so it is not sent twice. Keeps what this one shows.
    function videoStill(t, until, at) {
        const segs = ink.segments, end = segs[segs.length - 1], last = t.last;
        const ahead = ink.shown(until).slice(segs.length).map(s => s.to.x + ' ' + s.to.y).join();  // (the guess)
        if (last.key !== t.pic.key) t.whole = true;  // (another look)
        const still = !t.whole && !t.changed && samePen(at, last.at) && last.segs === segs && last.count === segs.length && last.ahead === ahead &&
            !(end && end.to.t > last.until) && last.dot === DOT.color && last.size === DOT.size && last.unit === t.unit &&
            last.on === showPen && last.exclude === layerOn[0];
        last.at = at;
        last.until = until === undefined ? Infinity : until;  // (all there is was drawn)
        last.segs = segs;
        last.count = segs.length;
        last.ahead = ahead;
        last.key = t.pic.key;
        last.dot = DOT.color;
        last.size = DOT.size;
        last.unit = t.unit;
        last.on = showPen;
        last.exclude = layerOn[0];
        return still;
    }
    // A rect of raw (its pixels) changed in t's picture: what of its canvas the next frame draws again.
    // (In Safari each side by its own scale: a view's two differ a little, as viewSize rounds each side on
    // its own, and by the width's alone the rect ended a row or two short low on the page.)
    function videoChanged(t, d) {
        const k = t.out.width / raw.width, ky = penVideo ? t.out.height / raw.height : k;
        const x = Math.floor(d.x * k) - 1, y = Math.floor(d.y * ky) - 1;
        const r = {x, y, w: Math.ceil((d.x + d.w) * k) + 1 - x, h: Math.ceil((d.y + d.h) * ky) + 1 - y};
        t.changed = t.changed ? union(t.changed, r) : r;
    }
    // The pen's video (#632, penVideo only). Safari gives a page 60 animation frames a second on any
    // display and may show what one drew a frame late, but shows a video of a canvas as its frames
    // are sent. So while the pen is near a <video> lies over the view and the pen's canvases, its
    // canvas (out) as big as the view and drawn as video PiP's is (videoDraw) on the quick clock, as
    // far as the playout has got: a quicker copy of what is under it, which goes on as before in
    // animation frames. Its picture is the view's own pixels in memory (viewPic), so it has no base.
    // It shows only once a frame drawn since it was last hidden has been presented, no older than the
    // canvases under it (pvidSeen), and hides at once when it may not (pvidMay), when frames sent
    // are not presented for PVID_STALL ms, and PVID_REST ms after the pen has left and the last of its ink is
    // in the picture (pvidRest: nothing of it runs from then on). Hidden is opacity 0: Safari pauses
    // a muted video that is not visible. Made when the pen first comes, let go (pvidDrop) when Live
    // view stops, when the picture goes to another window, and when it fails, which includes
    // PVID_TRIES frames presented (a second of them) with none fit to show: it would cost all it costs
    // for nothing. It is made again when the pen comes next.
    // PVID_LATE: a frame drawn longer ago than this (an update of the page and a half) covers nothing
    // while newer ones are on their way.
    const PVID_STALL = 250, PVID_GONE = 2000, PVID_REST = 500, PVID_LATE = 25, PVID_TRIES = 60;
    // Whether the pen's video may cover the canvases now: the view shows the picture, whole, at its size
    // and in its look, and nothing else is done to it (Transparent paper, which a video has not;
    // Monitor mode; another window or PiP; a hidden tab; dimmed or asleep; a zoom under way; enlarged,
    // which the browser does pixelated to a canvas only).
    function pvidMay() {
        const s = shownSize;
        return fastConnected && kindleState === 0 && !clear && !monitor && !popout.win && !vpip.on && !document.hidden && !gesture &&
            !!s && !s.up && !layoutQueued && laidRatio === (window.devicePixelRatio || 1) && view.width === s.w && view.height === s.h &&
            !!(viewPic.img || viewPic.done) && !viewPic.whole && viewPic.w === view.width && viewPic.h === view.height && viewPic.key === tableKey;
    }
    function pvidCheck() { if (pvid.live && !pvidMay()) pvidHide(); }
    // The same, asked before each quick frame: hidden at once, no timer kept for it, and nothing left
    // of it once the pen has gone. A pixel ratio changed (another display) with no resize is laid out.
    function pvidReady() {
        if (pvidMay()) return true;
        pvidHide();
        if (!ink.pen) pvid.live = false;
        if (laidRatio !== (window.devicePixelRatio || 1) && !layoutQueued) layoutSoon();
        return false;
    }
    // The pen came (or is here still): its video goes on from the next quick frame.
    function pvidWake() {
        if (!ink.pen) { pvid.off = false; return; }
        if (pvid.off || pvid.live || vpip.on || popout.win) return;
        pvid.live = true;
        pvid.restAt = 0;
        if (pvid.video && pvid.video.paused) pvidPlay();
    }
    function pvidPlay() {
        const v = pvid.video, played = v.play();
        if (played && played.catch) played.catch(() => { if (pvid.video === v) pvidDrop(true); });
    }
    function pvidMake() {
        const out = document.createElement('canvas'), v = document.createElement('video');
        try {
            // (in memory: each frame sent is read back whole, 0.7 ms at 1326 x 1768, 4 to 5 from the GPU)
            const c = out.getContext('2d', {alpha: false, willReadFrequently: true});
            out.width = view.width;
            out.height = view.height;
            const stream = out.captureStream(0), track = stream.getVideoTracks()[0];
            v.className = 'penvideo';
            v.muted = v.autoplay = v.playsInline = v.disablePictureInPicture = v.disableRemotePlayback = true;
            v.controls = false;
            v.setAttribute('aria-hidden', 'true');
            v.setAttribute('x-webkit-airplay', 'deny');
            v.style.cssText = penLayer.style.cssText;
            v.srcObject = stream;
            track.onended = () => { if (pvid.track === track) pvidDrop(true); };
            Object.assign(pvid, {out, outCtx: c, track, video: v, pic: viewPic, layer: pvidLayer, frame: frameRequester(stream, track), whole: true,
                seen: (now, meta) => { if (pvid.video === v) pvidSeen(meta || {}); }});
        } catch (e) { pvid.live = false; pvid.off = true; return false; }
        stage.append(v);
        // (once the frame it is made in is done with: a first play() took 118 ms, which is no part of the
        // drawing and earns the page no rest)
        Promise.resolve().then(() => { if (pvid.video === v) pvidPlay(); });
        return true;
    }
    // Its canvas for a see-through run (FastInk.draw's layer), in memory as out is: the page's own,
    // on the GPU, would be read back whole at each frame (measured: 2 to 3 ms a frame, 1 with this).
    // Made when the first such run is drawn, so a pen that covers never has it.
    const pvidLayer = {made: null, get canvas() { return this.at().canvas; }, get ctx() { return this.at().ctx; }, at() {
        const {width, height} = pvid.out;
        if (!this.made) {
            const canvas = document.createElement('canvas');
            this.made = {canvas, ctx: canvas.getContext('2d', cpu)};
        }
        const c = this.made.canvas;
        if (c.width !== width || c.height !== height) { c.width = width; c.height = height; }
        return this.made;
    }};
    function pvidDrop(off) {
        pvid.live = false;
        pvid.off = !!off && !!ink.pen;  // (gone already: its next coming tries again)
        const {video, track, out} = pvid;
        if (!video) return;
        pvidHide();
        Object.assign(pvid, {out: null, outCtx: null, track: null, video: null, pic: null, layer: null, frame: null, seen: null, waits: 0, asked: false});
        if (pvidLayer.made) pvidLayer.made.canvas.width = pvidLayer.made.canvas.height = 0;
        pvidLayer.made = null;
        track.onended = null;
        if (track.stop) track.stop();
        video.srcObject = null;
        video.remove();
        out.width = out.height = 0;
    }
    // Off the canvases, at once: they are drawn as far as the playout has got in the same paint. What
    // shows next is a frame drawn whole after this.
    function pvidHide() {
        pvid.whole = true;
        pvid.sent.length = pvid.presented = 0;
        if (!pvid.shown) return;
        pvid.shown = false;
        pvid.video.classList.remove('shown');
        penSoon();
    }
    function pvidRest() {
        pvid.live = false;
        pvid.restAt = 0;
        pvidHide();
    }
    function pvidRestSoon(ms) {
        if (pvid.resting) return;
        pvid.resting = true;
        later(ms, () => {
            pvid.resting = false;
            if (!pvid.live || !pvid.restAt) return;  // (the pen came back)
            const left = pvid.restAt - performance.now();
            if (left > 0) pvidRestSoon(left);
            else pvidRest();
        });
    }
    // A quick frame of it: what a batch brought first (while it shows; else the animation frame
    // does that, as before), then the ink and the dot as far as the playout has got.
    // waits: that batch's picture is for the next frame (pictureWaits).
    function pvidFrame(now, waits) {
        if (!pvid.video) {
            if (!ink.pen) pvid.live = false;  // (it went while the tab was hidden)
            if (!pvid.live || !pvidMake()) return;
        }
        if (pvid.shown && !waits) {
            pictureNow();  // (the animation frame asked with it draws the canvases)
            now = performance.now();  // (the pen as far as it is after that, and its ages)
        }
        const w = view.width, h = view.height;
        if (pvid.out.width !== w || pvid.out.height !== h) {
            pvid.out.width = w;
            pvid.out.height = h;
            pvid.whole = true;
        }
        const until = playout.clock(now, pvid.shown ? 'video' : null), guess = guessAt(until, now), at = dotShown() ? guess || ink.penAt(until) : null;
        if (pvid.shown) sampleAges(until, now);
        pvid.unit = w / shownSize.cssW;
        const still = videoStill(pvid, until, at);
        if (!still && videoDraw(pvid, pvid.outCtx, until, at)) pvidSend(now);
        if (ink.pending(until) || (guess && !still)) quickSoon();
        else if ((guess || playout.waiting(now)) && !quickWant) {
            quickSoon();
            quickIdle = true;
        }
        if (at || ink.pending(until) || (drawable() && ink.segments.length)) pvid.restAt = 0;
        else if (!pvid.restAt) {
            pvid.restAt = now + PVID_REST;
            pvidRestSoon(PVID_REST);
        }
    }
    function pvidSend(now) {
        pvid.sent.push({at: now, under: frameCount});
        if (!pvid.waits) pvid.waits = now;
        pvidAsk();  // (first: the frame may be presented before this returns)
        pvid.frame();
        if (!pvid.watched) {
            pvid.watched = true;
            later(PVID_STALL, pvidWatch);
        }
    }
    function pvidAsk() {
        if (pvid.asked) return;
        pvid.asked = true;
        pvid.video.requestVideoFrameCallback(pvid.seen);
    }
    // A frame of it was presented: the last one whose drawing began by captureTime (Safari names when
    // it took the frame, as its drawing ended, in this page's own time, to the ms), so those before it
    // are no longer out. It is shown if it has the view's size and never takes the pen or the picture
    // back: the canvases have had no animation frame since it was drawn (but for one that has only
    // just run, which is not on the screen yet), and it was drawn no longer ago than PVID_LATE (after
    // the page was held up, the canvases are brought up to date in this same paint); or it is the last
    // there is and nothing waits to be drawn, so it has all that they have. Where no time comes with it:
    // the second one since it was hidden, with no new picture waiting.
    function pvidSeen(meta) {
        pvid.asked = false;
        const now = performance.now(), at = meta.captureTime, sent = pvid.sent;
        const timed = typeof at === 'number' && Math.abs(now - at) < PVID_GONE;
        let f = null;
        if (timed) while (sent.length && sent[0].at <= at + 1) f = sent.shift();
        else { sent.splice(0, sent.length - 1); f = sent[0]; }
        pvid.waits = timed && sent.length ? now : 0;
        if (pvid.waits) pvidAsk();
        if (pvid.shown || !pvid.live || !f) return;
        pvid.presented++;
        const canvases = now - frameAt < QUICK_GAP ? frameCount - 1 : frameCount;
        const right = timed ? (f.under >= canvases && now - f.at <= PVID_LATE) || (!sent.length && (!quickWant || quickIdle) && !pvid.changed) :
            pvid.presented > 1 && !pvid.changed;
        if (right && meta.width === view.width && meta.height === view.height && pvidMay()) {
            pvid.shown = true;
            pvid.video.classList.add('shown');
        } else if (pvid.presented >= PVID_TRIES) pvidDrop(true);
    }
    // Frames sent and none presented: hidden after PVID_STALL, still tried (whole) until PVID_GONE,
    // then let go until the pen comes next.
    function pvidWatch() {
        pvid.watched = false;
        if (document.hidden) pvid.waits = 0;  // (a hidden tab is shown none)
        if (!pvid.video || !pvid.waits) return;
        const late = performance.now() - pvid.waits;
        if (late >= PVID_GONE) { pvidDrop(true); return; }
        if (late >= PVID_STALL) {
            pvidHide();
            if (pvid.video.paused) pvidPlay();  // (the browser paused it)
        }
        pvid.watched = true;
        later(late < PVID_STALL ? PVID_STALL - late : PVID_STALL, pvidWatch);
    }
    function samePen(a, b) { return a === b || (!!a && !!b && a.x === b.x && a.y === b.y && a.state === b.state); }
    // The pen moved, came, went, or was switched off: on the page at the next frame, in film now (it
    // is drawn as frames come, so a recording goes on while the tab is hidden).
    function movePen(next, at) {
        placePen(next, at);
        penSoon();
    }
    // The pen's place in film, now (pen: where the page draws it at its next frame; penReal: where its
    // samples have it, which alone is recorded).
    function placePen(next, at = next) {
        pen = next;
        penReal = at;
        const was = filmPen;
        filmPen = filmMark();
        if (was) filmDraw(was.box.x, was.box.y, was.box.w, was.box.h);
        if (filmPen) filmDraw(filmPen.box.x, filmPen.box.y, filmPen.box.w, filmPen.box.h);
    }
    // Film is kept only for recording; the pop-out renders the live canvases directly.
    function filming() { return !!recorder; }
    // The mark's unit in film, which has the screen's own pixels: about as big as on a laptop at Fit.
    function filmMark() {
        if (!filming() || !showPen) return null;
        const unit = Math.max(1, Math.round(Math.min(film.width, film.height) / 620));
        return penMark(penReal, fitIn.k, unit, fitIn.x, fitIn.y, DOT);
    }
    // A rect of film (its own pixels) drawn again: shown there (the paper first while it is clear in
    // a recording with no transparency), then the pen's mark where it falls. Only while filming,
    // unless forced (a first frame for the video).
    function filmDraw(x, y, w, h, force) {
        if (!force && !filming()) return;
        const x0 = Math.max(0, Math.floor(x)), y0 = Math.max(0, Math.floor(y));
        const x1 = Math.min(film.width, Math.ceil(x + w)), y1 = Math.min(film.height, Math.ceil(y + h));
        if (x1 <= x0 || y1 <= y0) return;
        let rx0 = x0, ry0 = y0, rx1 = x1, ry1 = y1;  // (what was drawn again: the mark goes back over all of it)
        const paper = flat && shownLook && shownLook.clear ? (shownLook.invert ? [0, 0, 0] : shownLook.light) : null;  // (shown's look)
        if (fitIn.k < 1) {
            // Smaller than the screen (a recording at its
            // encoder takes only smaller): each film pixel the mean of what it covers, as on the page.
            const pw = Math.max(1, Math.round(shown.width * fitIn.k)), ph = Math.max(1, Math.round(shown.height * fitIn.k));
            const kx = shown.width / pw, ky = shown.height / ph;
            filmCtx.clearRect(x0, y0, x1 - x0, y1 - y0);
            const d = {x: (x0 - fitIn.x) * kx, y: (y0 - fitIn.y) * ky, w: (x1 - x0) * kx, h: (y1 - y0) * ky};
            const out = areaAverage((x, y, w, h) => shownCtx.getImageData(x, y, w, h).data, shown.width, shown.height, pw, ph, d, paper);
            if (out) {
                const img = filmCtx.createImageData(out.w, out.h);
                img.data.set(out.data);
                const ox = fitIn.x + out.x, oy = fitIn.y + out.y;
                filmCtx.putImageData(img, ox, oy);
                rx0 = Math.min(rx0, ox); ry0 = Math.min(ry0, oy);
                rx1 = Math.max(rx1, ox + out.w); ry1 = Math.max(ry1, oy + out.h);
            }
            if (filmPen) {
                filmCtx.save();
                filmCtx.beginPath();
                filmCtx.rect(rx0, ry0, rx1 - rx0, ry1 - ry0);
                filmCtx.clip();
                drawMark(filmCtx, filmPen);
                filmCtx.restore();
            }
            if (recorder && recorder.frame) recorder.frame();
            return;
        }
        filmCtx.save();
        filmCtx.beginPath();
        filmCtx.rect(x0, y0, x1 - x0, y1 - y0);
        filmCtx.clip();
        filmCtx.clearRect(x0, y0, x1 - x0, y1 - y0);
        const pw = shown.width * fitIn.k, ph = shown.height * fitIn.k;
        if (paper) {
            filmCtx.fillStyle = 'rgb(' + paper.join(',') + ')';
            filmCtx.fillRect(fitIn.x, fitIn.y, pw, ph);
        }
        const cw = x1 - x0, ch = y1 - y0;
        if (fitIn.k === 1) filmCtx.drawImage(shown, x0 - fitIn.x, y0 - fitIn.y, cw, ch, x0, y0, cw, ch);
        else filmCtx.drawImage(shown, fitIn.x, fitIn.y, pw, ph);
        if (filmPen) drawMark(filmCtx, filmPen);
        filmCtx.restore();
        if (recorder && recorder.frame) recorder.frame();  // (CodecRecorder: film changed)
    }
    // All of film again, at the size it keeps (a recording's) or shown's: its mark worked out anew.
    // The recording buffer follows the shown picture until recording fixes its size.
    function filmAll(force) {
        const want = {w: shown.width, h: shown.height};
        if (!recorder && (film.width !== want.w || film.height !== want.h)) {
            film.width = want.w;
            film.height = want.h;
        }
        fitIn = filmFit(shown.width, shown.height, film.width, film.height);
        filmPen = filmMark();
        filmDraw(0, 0, film.width, film.height, force);
    }
    // A rect of shown (its pixels) changed: the same in film.
    function filmShown(x, y, w, h) {
        if (!filming()) return;
        if (fitIn.k > 1) filmDraw(0, 0, film.width, film.height);  // (scaled up: all of it, no seams)
        else if (fitIn.k < 1) {  // (averaged: the film pixels the rect reaches, whole)
            const k = fitIn.k, fx = Math.floor(x * k), fy = Math.floor(y * k);
            filmDraw(fitIn.x + fx, fitIn.y + fy, Math.ceil((x + w) * k) - fx + 1, Math.ceil((y + h) * k) - fy + 1);
        } else filmDraw(x + fitIn.x, y + fitIn.y, w, h);
    }
    // Record's button says what it makes: Record (MP4), or Record (WebM) with why in its tooltip where
    // it cannot be an MP4; plain Record while it is not known yet (the H.264 probe is a promise) or the
    // browser names none. The MP4's tooltip says how (the codec and size VideoEncoder takes). The
    // rail shows it as an icon, its words in the tooltip and to screen readers; pressed while it records.
    function recordLabel() {
        if (!canRecord) return;
        recordButton.setAttribute('aria-pressed', String(!!recorder));
        if (recorder) {
            recordButton.textContent = recordButton.title = words.stop;
            return;
        }
        const viaRecorder = window.MediaRecorder ? t => MediaRecorder.isTypeSupported(t) : () => false;
        recordAs = recordType(viaRecorder, h264 || null);
        const waiting = h264 === undefined && !(recordAs.via === 'recorder' && recordAs.ext === 'mp4');
        recordButton.textContent = waiting || !recordAs.ext ? words.record : recordAs.ext === 'mp4' ? words.recordMp4 : words.recordWebm;
        const how = waiting ? '' : recordAs.why ? words.webmBrowser :
            recordAs.film ? recordAs.film.codec + ', ' + recordAs.film.width + ' x ' + recordAs.film.height + ' (WebCodecs, ' +
                recordAs.film.format + (recordAs.film.hw ? ', ' + recordAs.film.hw : '') + ')' : '';
        recordButton.title = recordButton.textContent + (how ? '\n' + how : '');
    }
    // The first of filmChoices that VideoEncoder takes for a w x h screen, asked when a hello gives the
    // size (and again, past the one that failed, when an encoder refused once it began). The answer
    // is a promise: Record's button says Record until it comes.
    function probeH264(w, h, again) {
        const size = w + 'x' + h;
        if ((probing === size && !again) || !window.VideoEncoder || !window.VideoFrame || !VideoEncoder.isConfigSupported) {
            if (!window.VideoEncoder || !window.VideoFrame || !VideoEncoder.isConfigSupported) h264 = null;
            return;
        }
        probing = size;
        h264 = undefined;
        recordLabel();
        (async () => {
            let found = null;
            for (const c of filmChoices(w, h)) {
                if (failedFilms.has(JSON.stringify(c))) continue;
                try {
                    const r = await VideoEncoder.isConfigSupported(filmConfig(c.codec, c.width, c.height, c.format, c.hw));
                    if (r && r.supported) {
                        found = c;
                        break;
                    }
                } catch (e) { /* not this one */ }
                if (probing !== size) return;
            }
            if (probing !== size) return;  // (another size was asked meanwhile: its answer counts)
            h264 = found;
            recordLabel();
        })();
    }
    // The changed rect of raw (dirty, its pixels) drawn where the picture is: in view, or in video
    // PiP's picture while that floats (the page's view is off meanwhile, and catches up after).
    // spent: the tiles in it where the browser draws the picture, let go of behind it: WebKit keeps
    // what it is asked to draw until a hundred such have gathered, and a picture let go of is what
    // sends them on, so the drawing begins now and not as the next frame is read back. Those that nothing draws go
    // with the next batch, and at once while nobody sees the picture (read): a covered page's streams go on for hours.
    const spent = [];
    function freeSpent() { for (const b of spent.splice(0)) b.close(); }
    // begun: what of the picture is scaled and not in its look yet ({p, d: the rect of raw, at: when it goes on}).
    // With transparent paper the page copies the picture's pixels (layLook), and such a read waits for all that the
    // browser was asked to draw: 11 ms for a whole page, 2 for a tile. So the scaling is asked for first (picBegin),
    // and the look laid on once that should be there, which takes 1 ms and 0.3. What the batches in it vouch for
    // waits with it (false: they are not painted yet).
    let begun = null;
    function present() {
        const p = vpip.on ? vpip.pic : viewPic, now = performance.now();
        let d = raw.width ? dirty : null, scaled = false;
        dirty = null;
        if (begun && (begun.p !== p || !raw.width)) begun = null;  // (it is elsewhere now, drawn whole there)
        if (d && picBegin(p, d)) {
            const ms = QUICK_GAP + drawing(p, d);
            if (begun) begun.d = union(begun.d, d);
            else {
                begun = {p, d, at: now + ms};
                ticker.after(ms, () => penSoon());
            }
            d = null;
        }
        if (begun && !d && now < begun.at) {
            freeSpent();
            return false;
        }
        if (begun) {
            scaled = !d;
            d = d ? union(begun.d, d) : begun.d;
            begun = null;
        }
        if (d) {
            picUpdate(p, d, scaled);
            if (vpip.on) videoChanged(vpip, d);
            else if (pvid.out) videoChanged(pvid, d);
            if (byBrowser && !scaled) drawing(p, d);
        }
        freeSpent();
        return true;
    }
    // The ms from now till the browser has scaled the rect d of raw for the picture p, about, its tiles with it: for
    // all of it 12, up to 32 in a view near the screen's size, 85 from a copy twice as large (scaleArea), after what
    // it was at (busy). For more than a quarter of the screen the pen's next frame leaves it that long: read back
    // sooner, it would hold the page for the rest.
    let busy = 0;
    function drawing(p, d) {
        const now = performance.now(), all = raw.width * raw.height, share = d.w * d.h / all;
        busy = Math.max(busy, now) + share * (twice && twice.canvas.width > raw.width ? 85 : Math.max(12, 32 * p.canvas.width * p.canvas.height / all));
        if (share > 0.25) {
            quickAt = now;
            quickGap = Math.max(QUICK_GAP, busy - now);
        }
        return busy - now;
    }
    // A canvas the picture shows in, at its own size, at most the screen's (#616): the view, and video
    // PiP's base. plain: its pixels' levels before the look (grayAverage of raw: each the mean of
    // what it covers, so 1 px lines keep their weight; one of the Kindle's pixels each at its size);
    // img: those in the look (lookRect, table), kept with a Uint32Array over its bytes (px), and key,
    // the look they are in. A rect of raw that changed reads that rect, a band at a time, and puts
    // the pixels it reaches; a look step reads nothing: it lays the new look on plain and puts img,
    // at the canvas's size, and only when the look is another (letting a slider go changes none).
    // A new size takes the whole picture at the next update (whole).
    // Where the browser draws it (byBrowser) it has scaled and done, canvases in memory, for plain and img
    // (clear: done has transparent paper).
    function picture(canvas, ctx) {
        return {canvas, ctx, w: 0, h: 0, plain: null, img: null, px: null, scaled: null, done: null, clear: false, key: '', whole: true};
    }
    // The same picture with no loop of this page's over its pixels (#641). Safari never compiles the JavaScript of a
    // plain http page on another machine, as Live view's always is: it is interpreted, and there grayAverage and
    // lookRect hold the page for 20 ms and more at each tile while the pen writes, and for half a second at a page
    // turn. The browser's own drawing is compiled, and done outside the page's thread: drawImage at 'medium' into a
    // canvas in memory gives in WebKit the mean of the area each pixel covers, and the look is laid on by blending
    // (layLook). Both are within 2 levels of 255 of the loops, up to 4 with paper that is transparent and inverted,
    // as a canvas rounds a color that is nearly clear (docs/TESTING.md). The loops stay for every other browser, and
    // take over here should this one not draw so (drawsAlike) or a canvas fail (picDrawn).
    function memory(w, h) {
        const canvas = document.createElement('canvas'), ctx = canvas.getContext('2d', cpu);
        canvas.width = w;
        canvas.height = h;
        return {canvas, ctx};
    }
    // A canvas again at w x h (which clears it only where that is another size).
    function resize(m, w, h) {
        if (m.canvas.width !== w) m.canvas.width = w;
        if (m.canvas.height !== h) m.canvas.height = h;
        return m;
    }
    // The rect of a dw x dh picture that the rect d of its sw x sh source reaches (grayAverage's), or null.
    function reached(sw, sh, dw, dh, d) {
        const kx = sw / dw, ky = sh / dh;
        const x = Math.max(0, Math.floor(d.x / kx)), y = Math.max(0, Math.floor(d.y / ky));
        const x1 = Math.min(dw, Math.ceil((d.x + d.w) / kx)), y1 = Math.min(dh, Math.ceil((d.y + d.h) / ky));
        return x1 > x && y1 > y ? {x, y, w: x1 - x, h: y1 - y} : null;
    }
    // The rect r of c, a dw x dh canvas in memory, from all of the canvas from: always the whole of it, in a clip, or
    // the pixels would fall elsewhere than in a picture drawn whole. (Here and in layLook all that a drawing needs is
    // set with it: a browser whose drawing process ended goes on with a new one, which knows nothing set before.)
    // Just under from's own size (a side over 0.995 of it, each side by itself) WebKit takes no mean at any quality,
    // and pixels come up to 75 levels off. There it is given a copy twice as large each way, whose pixels are from's,
    // four of each: as much of twice as r needs, made for each r.
    let twice = null;
    function scaleArea(c, from, dw, dh, r) {
        const sw = from.width, sh = from.height;
        if (Math.max(dw / sw, dh / sh) > 0.99 && (dw !== sw || dh !== sh)) {
            twice = twice || memory(1, 1);
            const grown = twice.canvas.width !== sw * 2 || twice.canvas.height !== sh * 2, t = resize(twice, sw * 2, sh * 2).ctx;
            if (grown) {  // (one larger than this browser makes takes nothing and says nothing)
                t.fillRect(sw * 2 - 1, sh * 2 - 1, 1, 1);
                if (t.getImageData(sw * 2 - 1, sh * 2 - 1, 1, 1).data[3] < 128) throw new Error('too large a canvas');
            }
            const x = Math.max(0, Math.floor(r.x * sw / dw) - 1), y = Math.max(0, Math.floor(r.y * sh / dh) - 1);
            const w = Math.min(sw, Math.ceil((r.x + r.w) * sw / dw) + 1) - x, h = Math.min(sh, Math.ceil((r.y + r.h) * sh / dh) + 1) - y;
            t.imageSmoothingEnabled = false;
            t.drawImage(from, x, y, w, h, x * 2, y * 2, w * 2, h * 2);
            from = twice.canvas;
        }
        c.save();
        c.beginPath();
        c.rect(r.x, r.y, r.w, r.h);
        c.clip();
        c.globalCompositeOperation = 'copy';
        c.imageSmoothingEnabled = true;
        c.imageSmoothingQuality = 'medium';
        c.drawImage(from, 0, 0, from.width, from.height, 0, 0, dw, dh);
        c.restore();
    }
    // The rect r of from (opaque grays) in the look, at the same place of c: the light multiplied by the grays, which
    // are inverted by their difference from white. (The picture is blended onto the color: the color laid over the
    // picture takes WebKit four times as long.) With transparent paper each pixel is as opaque as it is dark, which no
    // blending makes of a gray: the grays' bytes are put back one byte on, where a pixel's blue is read as its opacity
    // (moved in one piece, no loop), and the ink's one color is laid where they are not (inkIn).
    let lent = null;  // (a canvas in memory for a rect at a time)
    function layLook(c, from, look, r) {
        const {x, y, w, h} = r;
        if (look.clear) {
            const img = from.getContext('2d').getImageData(x, y, w, h);
            img.data.copyWithin(1, 0);
            c.putImageData(img, x, y);
            inkIn(c, look, 'source-out', r);
            return;
        }
        const under = (to, color, blend, x, y) => {
            to.fillStyle = color;
            to.fillRect(x, y, w, h);
            to.globalCompositeOperation = blend;
        };
        if (look.invert) {
            const t = resize(lent, w, h).ctx;
            t.save();
            t.globalCompositeOperation = 'source-over';
            under(t, '#fff', 'difference', 0, 0);
            t.drawImage(from, x, y, w, h, 0, 0, w, h);
            t.restore();
        }
        c.save();
        c.beginPath();
        c.rect(x, y, w, h);
        c.clip();
        c.globalCompositeOperation = 'source-over';
        if (look.light.some(v => v !== 255)) under(c, 'rgb(' + look.light.join(',') + ')', 'multiply', x, y);
        if (look.invert) c.drawImage(lent.canvas, 0, 0, w, h, x, y, w, h);
        else c.drawImage(from, x, y, w, h, x, y, w, h);
        c.restore();
    }
    // The ink's color in the rect of c, which has transparent paper: as opaque as c's pixels ('source-in'), or as they
    // are not ('source-out').
    function inkIn(c, look, how, {x, y, w, h}) {
        c.save();
        c.beginPath();
        c.rect(x, y, w, h);
        c.clip();
        c.globalCompositeOperation = how;
        c.fillStyle = look.invert ? 'rgb(' + look.light.join(',') + ')' : '#000';
        c.fillRect(x, y, w, h);
        c.restore();
    }
    // Whether this browser draws so, asked once: lines 1 px wide scaled by three ratios and, each way, to one pixel
    // less, by pieces, against the sum of what they cover, and every fourth level in each kind of look against
    // lookTable's.
    // 2 levels at most, as it is to be. But Safari's protection against fingerprinting adds noise to the pixels a page
    // reads, its opacity too (4 levels at most, up to 1.5 on average), of which the picture itself has none: so where
    // what is opaque reads as a little less, 6 are let pass and 3 on average. Another scaler is tens off, and 4 on
    // average.
    function drawsAlike() {
        try {
            let worst = 0, noisy = false;
            lent = memory(1, 1);
            const paint = (c, v, x, y, w, h) => { c.fillStyle = 'rgb(' + v + ',' + v + ',' + v + ')'; c.fillRect(x, y, w, h); };
            const lines = (n, of, at) => Array.from({length: n}, (_, i) => i).filter(i => at.includes(i % of));
            const covered = (n, m, at) => Array.from({length: m}, (_, i) =>
                at.reduce((s, x) => s + Math.max(0, Math.min((i + 1) * n / m, x + 1) - Math.max(i * n / m, x)), 0) * m / n);
            for (const [sw, sh, w, h] of [[96, 48, 53, 27], [96, 48, 80, 41], [96, 48, 29, 13], [208, 12, 207, 12], [12, 208, 12, 207]]) {
                const from = memory(sw, sh), to = memory(w, h);
                const cols = lines(sw, 96, [3, 10, 19, 26, 37, 44, 55, 61, 72, 80, 91]), rows = lines(sh, 48, [5, 14, 22, 33, 41]);
                paint(from.ctx, 255, 0, 0, sw, sh);
                for (const x of cols) paint(from.ctx, 0, x, 0, 1, sh);
                for (const y of rows) paint(from.ctx, 0, 0, y, sw, 1);
                const x = Math.min(17, w >> 1), y = Math.min(7, h >> 1);
                for (const r of [{x: 0, y: 0, w: x, h}, {x, y: 0, w: w - x, h: y}, {x, y, w: w - x, h: h - y}]) scaleArea(to.ctx, from.canvas, w, h, r);
                const p = to.ctx.getImageData(0, 0, w, h).data, across = covered(sw, w, cols), down = covered(sh, h, rows);
                let sum = 0;
                for (let i = 0; i < w * h; i++) {
                    const off = Math.abs(p[i * 4] - 255 * (1 - across[i % w]) * (1 - down[Math.floor(i / w)]));
                    if (off > 6 || p[i * 4 + 3] < 249) return false;
                    worst = Math.max(worst, off);
                    noisy = noisy || p[i * 4 + 3] < 255;
                    sum += off;
                }
                if (sum > 3 * w * h) return false;
            }
            const levels = memory(64, 1), laid = memory(64, 1);
            for (let i = 0; i < 64; i++) paint(levels.ctx, i * 4, i, 0, 1, 1);
            for (const look of [[false, false], [true, false], [false, true], [true, true]].map(([invert, clear]) => ({invert, clear, light: [255, 200, 120]}))) {
                layLook(laid.ctx, levels.canvas, look, {x: 0, y: 0, w: 64, h: 1});
                const p = laid.ctx.getImageData(0, 0, 64, 1).data, want = new Uint8ClampedArray(lookTable(look).buffer);
                let sum = 0;
                for (let i = 0; i < 64; i++) for (let k = 0; k < 4; k++) {  // (a color as far as it shows)
                    const off = Math.abs(p[i * 4 + k] - want[i * 16 + k]) * (k < 3 ? want[i * 16 + 3] / 255 : 1);
                    if (off > 6) return false;
                    worst = Math.max(worst, off);
                    sum += off;
                }
                if (sum > 3 * 256) return false;
            }
            return worst <= 2 || noisy;
        } catch (e) { return false; }  // (no such canvas)
    }
    let byBrowser = penVideo && drawsAlike();
    // p drawn by the browser: what the rect d of raw reaches, or (no d) all of it in a new look. It is made in memory
    // (done), where a video's frame is laid from it, and shown from there by way of a canvas as big as the rect: the
    // view, on the GPU, keeps what is drawn on it until it is next shown, and would keep a copy of all of done for each
    // tile. (Video PiP's own canvas is in memory: it is done itself.) scaled: what d reaches is, already (picBegin).
    // false: it cannot be, and the loops do it from now on.
    function picDrawn(p, d, scaled) {
        try {
            const w = p.canvas.width, h = p.canvas.height, all = {x: 0, y: 0, w, h};
            if (!p.done || p.w !== w || p.h !== h) {
                p.scaled = resize(p.scaled || memory(w, h), w, h);
                p.done = p === viewPic ? resize(p.done || memory(w, h), w, h) : p;
                p.w = w;
                p.h = h;
                p.whole = true;
                if (twice) resize(twice, 1, 1);  // (four times the screen's memory, wanted at few sizes)
            }
            let r = p.whole ? all : d ? reached(raw.width, raw.height, w, h, d) : null;
            if (r && !(scaled && !p.whole)) scaleArea(p.scaled.ctx, raw, w, h, r);
            const recolored = !r && p.clear && tableLook.clear;  // (as opaque as it was, in another color)
            if (p.key !== tableKey) r = all;
            p.whole = false;
            if (!r) return true;
            if (recolored) inkIn(p.done.ctx, tableLook, 'source-in', r);
            else layLook(p.done.ctx, p.scaled.canvas, tableLook, r);
            p.key = tableKey;
            p.clear = tableLook.clear;
            if (p.done === p) return true;
            const c = p.ctx, t = resize(lent, r.w, r.h).ctx;
            t.save();
            t.globalCompositeOperation = 'copy';
            t.drawImage(p.done.canvas, r.x, r.y, r.w, r.h, 0, 0, r.w, r.h);
            t.restore();
            c.save();
            c.beginPath();
            c.rect(r.x, r.y, r.w, r.h);
            c.clip();
            c.globalCompositeOperation = 'copy';
            c.drawImage(lent.canvas, r.x, r.y);
            c.restore();
            return true;
        } catch (e) {
            byBrowser = false;
            p.scaled = p.done = null;
            return false;
        }
    }
    // What the rect d of raw reaches of p scaled, its look to come (present): where it has transparent paper, and
    // that rect is all it lacks.
    function picBegin(p, d) {
        const w = p.canvas.width, h = p.canvas.height;
        if (!byBrowser || !tableLook.clear || !p.done || p.whole || p.key !== tableKey || p.w !== w || p.h !== h) return false;
        const r = reached(raw.width, raw.height, w, h, d);
        try {
            if (r) scaleArea(p.scaled.ctx, raw, w, h, r);
            return true;
        } catch (e) {
            byBrowser = false;
            p.scaled = p.done = null;
            return false;
        }
    }
    // WebKit draws every canvas in a process of its own. When that ends (a crash, or the system wants its memory)
    // another takes over and all canvases are empty, with no event and no error, and each batch would draw its tiles
    // on a blank page until the next page turn. witness, one pixel painted once, tells: read back it is opaque, or
    // gone with the rest. Then the tile stream is opened anew, and all that its hello brings draws the page again.
    // (Nothing is drawn on it, so the read waits for nothing: 0.02 ms.) false: this browser does not give the pixel
    // back at all.
    let witness = null, tileStream = null;
    function canvasCheck() {
        if (!penVideo || witness === false || unwatched()) return;
        const kept = () => witness.getImageData(0, 0, 1, 1).data[3] > 127;
        try {
            if (witness && kept()) return;
            const lost = !!witness;
            witness = witness || memory(1, 1).ctx;
            witness.fillStyle = '#000';
            witness.fillRect(0, 0, 1, 1);
            if (!kept()) witness = false;
            else if (lost && tileStream) tileStream.end();
        } catch (e) { witness = false; }
    }
    function readRaw(x, y, w, h) { return rawCtx.getImageData(x, y, w, h).data; }
    // (scaled: picDrawn's)
    function picUpdate(p, d, scaled) {
        const w = p.canvas.width, h = p.canvas.height;
        if (!w || !h || !raw.width) return;
        if (byBrowser && picDrawn(p, d, scaled)) return;
        if (p.w !== w || p.h !== h || !p.img) {
            p.w = w;
            p.h = h;
            p.scaled = p.done = null;
            p.plain = new Uint8ClampedArray(w * h);
            p.img = p.ctx.createImageData(w, h);
            p.px = new Uint32Array(p.img.data.buffer, p.img.data.byteOffset, w * h);
            p.whole = true;
        }
        if (p.whole) d = {x: 0, y: 0, w: raw.width, h: raw.height};
        p.whole = false;
        const r = grayAverage(readRaw, raw.width, raw.height, w, h, d, p.plain);
        if (!r) return;
        if (p.key !== tableKey) {  // (in another look than the table's: all of it in this one)
            p.key = tableKey;
            lookRect(p.plain, w, table, p.px, 0, 0, w, h);
            p.ctx.putImageData(p.img, 0, 0);
            return;
        }
        lookRect(p.plain, w, table, p.px, r.x, r.y, r.w, r.h);
        p.ctx.putImageData(p.img, 0, 0, r.x, r.y, r.w, r.h);
    }
    // The look changed: all of p in it, from its levels (or, at a new size, the whole picture).
    // false: nothing to draw (no picture yet, or it is in that look already).
    function picLook(p) {
        if (!p || !(p.img || p.done) || !raw.width || p.key === tableKey) return false;
        if (byBrowser && picDrawn(p)) return true;
        if (!p.img || p.whole || p.w !== p.canvas.width || p.h !== p.canvas.height) {
            picUpdate(p, {x: 0, y: 0, w: raw.width, h: raw.height});
            return true;
        }
        p.key = tableKey;
        lookRect(p.plain, p.w, table, p.px, 0, 0, p.w, p.h);
        p.ctx.putImageData(p.img, 0, 0);
        return true;
    }
    const viewPic = picture(view, viewCtx);
    // A tile's or a layer's picture from its PNG. The browser decodes one on the thread that asks: 0.6 ms for a run of
    // 640 x 64, 25 for the 40 of a whole page, all in one go. So where the browser draws the picture (byBrowser) a
    // Worker asks (made from a Blob, so nothing is fetched), and puts it in memory, where the page draws it from in a
    // tenth of the time. A PNG it does not decode, and all it has had when it fails or lets one wait for DECODE_WAIT
    // ms, the page decodes itself, as every other browser's. The next tile has a new Worker where that one had ever
    // answered (answered), else none has. The wait of the first in line (oldest, waited) is counted from check to
    // check (checked), a second at most for each: a page held up or suspended has had no answer read, and runs its
    // timers first.
    const DECODE_WAIT = 2000;
    const decoder = {worker: null, next: 1, waiting: new Map(), answered: false, oldest: 0, waited: 0, checked: 0};
    function decodeHere(...parts) { return createImageBitmap(new Blob(parts, {type: 'image/png'})); }
    function decode(png) {
        if (!byBrowser) return decodeHere(png);
        const parts = grayPng(png);
        if (decoder.worker === null) {
            decoder.worker = false;
            try {
                const src = 'onmessage=function(e){var n=e.data[0];createImageBitmap(new Blob(e.data[1],{type:"image/png"})).then(function(b){' +
                    'var c=new OffscreenCanvas(b.width,b.height);c.getContext("2d",{willReadFrequently:true}).drawImage(b,0,0);b.close();' +
                    'var m=c.transferToImageBitmap();postMessage([n,m],[m])}).catch(function(){postMessage([n])})}';
                const url = URL.createObjectURL(new Blob([src], {type: 'text/javascript'})), w = new Worker(url);
                w.onmessage = e => { decoder.answered = true; decoded(e.data[0], e.data[1]); };
                w.onerror = w.onmessageerror = decoderGone;
                decoder.worker = w;
            } catch (e) { /* none: here */ }
        }
        if (!decoder.worker) return decodeHere(...parts);
        return new Promise(done => {
            const n = decoder.next++;
            decoder.waiting.set(n, {parts, done});
            decoder.worker.postMessage([n, parts]);
        });
    }
    function decoded(n, bmp) {
        const w = decoder.waiting.get(n);
        if (!w) { if (bmp) bmp.close(); return; }  // (it came after all)
        decoder.waiting.delete(n);
        w.done(bmp || decodeHere(...w.parts));
    }
    function decoderGone() {
        if (!decoder.worker) return;
        decoder.worker.terminate();
        decoder.worker = decoder.answered ? null : false;
        decoder.answered = false;
        for (const n of [...decoder.waiting.keys()]) decoded(n);
    }
    function decoderCheck() {
        const now = performance.now(), first = decoder.waiting.size ? decoder.waiting.keys().next().value : 0;
        decoder.waited = first && first === decoder.oldest ? decoder.waited + Math.min(1000, now - decoder.checked) : 0;
        decoder.oldest = first;
        decoder.checked = now;
        if (decoder.waited >= DECODE_WAIT) decoderGone();
    }
    // WebKit takes a gray PNG's levels through a profile of its own, and they come up to 2 off, red, green and blue not
    // alike; the loops read the red alone, but a canvas laid on another keeps all three. Named as places in a palette
    // of the 256 grays, the same bytes come out as they are: another header (one for each size of tile), nothing else.
    // A PNG of another kind (a layer's, with opacity) stays as it is.
    const grayHeads = new Map();
    function grayPng(b) {
        if (b.length < 45 || b[12] !== 73 || b[24] !== 8 || b[25] !== 0 || b[28] !== 0) return [b];  // (73: IHDR's I; 8 bits, gray, not interlaced)
        const d = new DataView(b.buffer, b.byteOffset, 33), key = d.getUint32(16) + 'x' + d.getUint32(20);
        let head = grayHeads.get(key);
        if (!head) {
            const palette = new Uint8Array(4 + 768);
            head = new Uint8Array(33 + 8 + palette.length);
            const chunk = (at, body) => {  // (its length, its name and what it holds, the checksum of the two)
                let sum = -1;
                for (const v of body) for (let i = 0, x = sum ^= v; i < 8; i++) sum = x = x & 1 ? x >>> 1 ^ 0xedb88320 : x >>> 1;
                const to = new DataView(head.buffer);
                to.setUint32(at, body.length - 4);
                head.set(body, at + 4);
                to.setUint32(at + 4 + body.length, ~sum);
            };
            palette.set([80, 76, 84, 69]);  // (PLTE)
            for (let i = 0; i < 768; i++) palette[4 + i] = Math.floor(i / 3);
            head.set(b.subarray(0, 8));
            const size = b.slice(12, 29);
            size[13] = 3;  // (by a palette)
            chunk(8, size);
            chunk(33, palette);
            if (grayHeads.size > 200) grayHeads.clear();
            grayHeads.set(key, head);
        }
        return [head, b.subarray(33)];
    }
    function presentSoon(x, y, w, h) {
        const r = {x, y, w, h};
        dirty = dirty ? union(dirty, r) : r;
        penQueued = true;
        frameSoon();
    }
    // The batches read since the last paint are on the page now, all their tiles in this same frame:
    // the picture is in their ink epoch, and the quick ink they vouch for goes. Their age is the
    // newest pen sample's in them (the Kindle's own handling, rendering, PNGs and the network
    // included), never the batch's: an ack-only batch counts too, a tile-less one with none not.
    function painted() {
        if (!batchInk) return;
        tileInk = batchInk;
        if (batchAck) {
            const fresh = paintedAck !== batchAck || paintedAckMs !== batchAckMs || paintedInk !== batchInk;
            paintedAck = batchAck;
            paintedAckMs = batchAckMs;
            paintedInk = batchInk;
            if (batchInk === penEpoch) ink.reconcile(batchAck, batchAckMs);
            // Layer-only batches can repeat the last watermark long after its ink was painted, and one that comes
            // for something else after a pause names the pen as it went: only one with the pen's touch in it counts.
            let drew = !fastConnected;  // (no samples to tell by)
            while (touched.length && ((touched[0] - batchAckMs) | 0) <= 0) { touched.shift(); drew = true; }
            if (debug && fresh && drew) ages.add(ages.tiles, performance.now(), batchAckMs);
        }
        batchAck = batchInk = 0;
        if (fastConnected) penSoon();  // (the dot plays out from the samples: drawPen)
    }
    // A stream of another version: this page is not that Grimoire's (a tab left open across an
    // update), and the Kindle serves the matching one with each load. Loaded again, once a minute
    // at most; where the page cannot remember when it last did (no storage), never.
    function protocolMismatch() {
        try {
            const now = Date.now(), last = Number(sessionStorage.getItem('grimoire.live.reload')) || 0;
            if (!(now - last >= 0 && now - last < 60000)) {
                sessionStorage.setItem('grimoire.live.reload', String(now));
                location.reload();
            }
        } catch (e) { /* no storage */ }
        throw new Error('unsupported live protocol');
    }
    function full() {
        const doc = activeDocument(), el = doc.documentElement;
        const done = doc.fullscreenElement ? doc.exitFullscreen() : el.requestFullscreen ? el.requestFullscreen() : null;
        if (done && done.catch) done.catch(() => {});  // (a PiP window may not go full screen)
    }
    // Picture in picture, the best this browser has (pipTiers, in order), and where one fails (a
    // window refused, a request rejected or thrown: #617, a browser's view that allows neither) the
    // next; where none floats the picture a line beside the rail says so (say). Document PiP and the
    // pop-out move the live picture itself (stage) to their window, with no video, second renderer,
    // stream connection or watcher: its animation frames, size and pixel ratio are that window's,
    // and this tab draws nothing until it closes and the same picture comes back. Video PiP floats a
    // video of the picture instead (vpip). Each call that opens a window comes first in the click,
    // which it needs.
    function pip() {
        if (popout.win) { popout.close(); return; }
        if (vpip.on) { vpipClose(); return; }
        say('');
        pipFrom(0);
    }
    function pipFrom(i) {
        const t = tiers[i], next = () => { if (!popout.win && !vpip.on) pipFrom(i + 1); };
        const tall = Math.round(((typeof screen !== 'undefined' && screen.availHeight) || 1000) * 0.5);
        const aspect = raw.width && raw.height ? raw.width / raw.height : 0.75;
        if (!t) say(words.pipNone);
        else if (t === 'document') {
            let asked = null;
            try {
                asked = window.documentPictureInPicture.requestWindow({width: Math.round(tall * aspect), height: tall});
            } catch (e) { /* refused: the next */ }
            if (!asked || !asked.then) { next(); return; }
            asked.then(win => { if (!popout.win && popout.adopt(win, 'pip')) wire(win); }, next);
        } else if (t === 'video') vpipOpen(next);
        else if (t === 'firefox') { if (!vpipFirefox()) next(); }
        else if (popout.open(Math.round(tall * 1.2 * aspect), Math.round(tall * 1.2))) wire(popout.win);
        else next();
    }
    function wire(win) {
        win.addEventListener('keydown', handleKeyDown);
        win.addEventListener('keyup', e => keyboard.up(e));
        win.addEventListener('blur', () => keyboard.release());
        win.addEventListener('resize', () => layoutSoon(true));
        win.addEventListener('fullscreenchange', () => layoutSoon());
        win.document.addEventListener('visibilitychange', () => {
            if (win.document.hidden) keyboard.release();
            inSight(win.document);
        });
    }
    // A line beside the rail for what a press of picture in picture could not do, for 10 s (the
    // rail does not fade meanwhile); '' takes it away.
    let noteTimer = 0;
    function say(text) {
        clearTimeout(noteTimer);
        note.textContent = text;
        note.hidden = !text;
        if (text) noteTimer = setTimeout(() => say(''), 10000);
    }
    // Video PiP (where there is no Document PiP: Safari, Chromium on plain http, and Firefox there,
    // whose own button floats a video): out, a canvas of its own as big as the PiP window's pixels,
    // is its video (captureStream(0): a frame only when requestFrame says it changed, none while
    // nothing does). base has the picture in it as on the page (vpip.pic, present: dirty rects
    // only, and only while it floats); drawPen lays it, the quick ink and the dot in out and sends
    // the frame. While it floats the page's view is off (a placeholder in its place), and frames come
    // from the ticker as well as animation frames, since the tab is usually hidden then. Made at the
    // first hello where it is this browser's tier and its capture sends frames only when asked, so a
    // click can float it at once (the video must have had a frame); where the capture would take
    // frames by itself (30 a second, used or not: #616), and where it is a tier to fall to, at the
    // press (now), which then cannot float it yet: the page says to press again.
    function vpipMake(now) {
        if (vpip.made || !raw.width || (!tiers.includes('video') && !tiers.includes('firefox'))) return;
        if (!now && (tier !== 'video' || !framesOnRequest())) return;
        vpip.made = true;
        const ff = !tiers.includes('video');  // (an older Firefox's own tier)
        // (In memory, as raw is: the capture takes each frame from out, which on the GPU can mean
        // reading all its pixels back at every frame; base is written from memory, putImageData.)
        vpip.base = document.createElement('canvas');
        vpip.baseCtx = vpip.base.getContext('2d', cpu);
        vpip.pic = picture(vpip.base, vpip.baseCtx);
        vpip.out = document.createElement('canvas');
        vpip.outCtx = vpip.out.getContext('2d', {alpha: false, willReadFrequently: true});
        vpip.scratch = document.createElement('canvas');
        vpip.scratchCtx = vpip.scratch.getContext('2d', cpu);
        try {
            // (Firefox floats only a video that is playing: frames as the canvas changes, at most 30 a
            // second, plus the keepalive below; elsewhere frames only when vpipDraw asks for one.)
            let stream = vpip.out.captureStream(ff ? 30 : 0);
            let track = stream.getVideoTracks()[0];
            vpip.frame = frameRequester(stream, track);
            if (!vpip.frame && !ff) {  // (no way to ask for frames: one that takes them)
                if (track && track.stop) track.stop();
                stream = vpip.out.captureStream(30);
                track = stream.getVideoTracks()[0];
            }
            vpip.track = track;
            const v = vpip.video = document.createElement('video');
            v.className = 'pipvideo';
            v.muted = true;
            v.playsInline = true;
            v.autoplay = true;
            v.srcObject = stream;
            v.addEventListener('enterpictureinpicture', e => vpipOn(e.pictureInPictureWindow));
            v.addEventListener('leavepictureinpicture', () => { if (!vpip.firefox) vpipOff(); });
            host.append(v);
        } catch (e) { vpip.video = null; return; }
        vpipFit();
        vpipDraw();  // (its first frame, at once)
        const played = vpip.video.play();
        if (played && played.catch) played.catch(() => {});
    }
    // Whether this browser's canvas capture sends a frame only when asked (frameRequester): asked
    // once, of a capture of a canvas of one pixel, stopped at once.
    function framesOnRequest() {
        if (vpip.onRequest === undefined) {
            vpip.onRequest = false;
            try {
                const c = document.createElement('canvas');
                c.width = c.height = 1;
                c.getContext('2d');
                const stream = c.captureStream(0), track = stream.getVideoTracks()[0];
                vpip.onRequest = !!frameRequester(stream, track);
                if (track && track.stop) track.stop();
            } catch (e) { /* no capture: none */ }
        }
        return vpip.onRequest;
    }
    // out and base sized to a w x h window (CSS pixels; half the screen's height before one is
    // known), the screen whole in it, in device pixels, at most the Kindle's own. base gets the
    // picture at its new size while it floats (vpipOn gives it the whole picture when it starts).
    function vpipFit(w, h) {
        const ratio = window.devicePixelRatio || 1, known = w && h;
        if (!known) h = w = ((typeof screen !== 'undefined' && screen.availHeight) || 1000) * 0.5 * ratio;
        else { w *= ratio; h *= ratio; }
        const k = Math.min(1, w / raw.width, h / raw.height);
        const exact = !penVideo ? null : known ? windowFit(raw.width, raw.height, w, h, ratio) : ratioFit(raw.width, raw.height, w, h);
        const ow = exact ? exact.w : Math.max(1, Math.round(raw.width * k)), oh = exact ? exact.h : Math.max(1, Math.round(raw.height * k));
        vpip.unit = ratio / Math.min(w / ow, h / oh);  // (the dot as big as on the page, in CSS pixels)
        if (vpip.out.width === ow && vpip.out.height === oh) return;
        vpip.out.width = vpip.base.width = ow;
        vpip.out.height = vpip.base.height = oh;
        if (penVideo && vpip.video) vpipShape(ow, oh);
        if (vpip.on) picUpdate(vpip.pic, {x: 0, y: 0, w: raw.width, h: raw.height});
        vpip.whole = true;
    }
    // Safari gives the PiP window the video's own shape (#632): the element has the picture's from the
    // start (its attributes, its CSS ratio; live.css's .shaped gives it a size worth measuring), and
    // out is in its exact ratio until the window is known (ratioFit), then the window's own pixels
    // (windowFit). After the screen turns both follow (a hello's vpipFit).
    function vpipShape(w, h) {
        const v = vpip.video;
        v.classList.add('shaped');
        v.setAttribute('width', String(w));
        v.setAttribute('height', String(h));
        v.style.aspectRatio = w + ' / ' + h;
    }
    // Whether the video knows its shape, out's as it is now: it has had a frame of it.
    function vpipShaped() {
        const v = vpip.video, o = vpip.out;
        return v.readyState >= 1 && v.videoWidth > 0 && Math.abs(v.videoWidth * o.height / o.width - v.videoHeight) < 1;
    }
    // A press before that (Safari would float it in another shape, or refuse): a frame is sent, and it is
    // floated when its shape has come, while the press still counts (a second); else the page says to
    // press again, and a second press that finds it so goes to the next tier.
    function vpipWait(ask, next) {
        const v = vpip.video;
        if (vpip.waited) { vpip.waited = false; next(); return; }
        vpip.waited = true;
        let over = false;
        const done = late => {
            if (over || (!late && !vpipShaped())) return;
            over = true;
            v.removeEventListener('loadedmetadata', shaped);
            v.removeEventListener('resize', shaped);
            if (!late) { vpip.waited = false; ask(); }
            else if (!vpip.on) say(words.pipAgain);
        };
        const shaped = () => done(false);
        v.addEventListener('loadedmetadata', shaped);
        v.addEventListener('resize', shaped);
        later(1000, () => done(true));
        if (v.paused) { const played = v.play(); if (played && played.catch) played.catch(() => {}); }
        vpip.whole = true;
        vpipDraw();
    }
    // A video made at this press has had no frame, and is floated by no browser before its first:
    // this press cannot float it, and the page says to press again (#616). One made before that the
    // browser would not float falls to the next tier (next).
    function vpipOpen(next) {
        const fresh = !vpip.made;
        vpipMake(true);
        if (!vpip.video) { next(); return; }
        const failed = () => {
            if (vpip.on) return;
            if (fresh) say(words.pipAgain);
            else next();
        };
        const ask = () => {
            let asked = null;
            try { asked = vpip.video.requestPictureInPicture(); } catch (e) { failed(); return; }
            if (asked && asked.then) asked.then(w => vpipOn(w), failed);
        };
        if (penVideo && !vpipShaped()) vpipWait(ask, next);
        else { vpip.waited = false; ask(); }
    }
    // Firefox: the video in the page in the picture's place, for its own picture-in-picture button
    // (shown while the pointer is on it, or in its context menu); Bring back ends it. Also where
    // Firefox would not float the video itself (the tier after 'video'). false: no video to show.
    function vpipFirefox() {
        vpipMake(true);
        if (!vpip.video) return false;
        vpip.firefox = true;
        vpipOn(null);
        return true;
    }
    function vpipOn(w) {
        if (w && !vpip.win) {
            vpip.win = w;
            // (refit at the next frame: a drag sends many, and each refit averages the whole picture)
            w.addEventListener('resize', () => { if (vpip.win === w) { vpip.refit = true; penSoon(); } });
        }
        if (w) vpipFit(w.width, w.height);
        if (vpip.on) return;
        pvidDrop();
        vpip.on = true;
        vpip.away = vpip.away || awayNote(vpip.firefox ? words.pipFirefoxHint : words.popoutActive, vpipClose);
        if (vpip.firefox) {
            vpip.video.classList.add('shown');
            vpip.away.insertBefore(vpip.video, vpip.away.lastChild);
        }
        stage.replaceWith(vpip.away);
        pipButton.setAttribute('aria-pressed', 'true');
        // A still page gives the video no new frames, and a browser may then show its window black or
        // (Firefox) offer no button for it: one frame a second keeps it playing (a copy, no averaging).
        if (vpip.keep && typeof clearInterval === 'function') clearInterval(vpip.keep);
        vpip.keep = setInterval(() => {
            if (!vpip.on || !vpip.track) return;
            vpip.outCtx.drawImage(vpip.out, 0, 0);
            if (vpip.frame) vpip.frame();
        }, 1000);
        picUpdate(vpip.pic, {x: 0, y: 0, w: raw.width, h: raw.height});
        vpip.whole = true;
        if (vpip.video.paused && vpip.video.play) {  // (a browser may have paused it, unseen in the page)
            const played = vpip.video.play();
            if (played && played.catch) played.catch(() => {});
        }
        penSoon();
    }
    function vpipOff() {
        if (!vpip.on) return;
        vpip.on = false;
        vpip.win = null;
        if (vpip.keep && typeof clearInterval === 'function') clearInterval(vpip.keep);
        vpip.keep = 0;
        if (vpip.firefox) {
            vpip.firefox = false;
            vpip.video.classList.remove('shown');
            host.append(vpip.video);
        }
        vpip.away.replaceWith(stage);
        vpip.away = null;
        pipButton.setAttribute('aria-pressed', String(!!popout.win));
        layoutSoon();
        presentSoon(0, 0, raw.width, raw.height);  // (the page's view, off meanwhile, catches up)
    }
    function vpipClose() {
        if (vpip.firefox || !document.pictureInPictureElement) { vpipOff(); return; }
        const done = document.exitPictureInPicture();  // (then leavepictureinpicture)
        if (done && done.catch) done.catch(() => vpipOff());
    }
    // This tab's note while the picture is elsewhere, with a button that brings it back.
    function awayNote(text, back) {
        const note = el('div', 'popout-placeholder');
        el('p', '', note).textContent = text;
        button(words.popoutReturn, back, note);
        return note;
    }
    // Record: film (shown and the pen) at 15 frames a second, as an MP4 wherever the browser can make
    // one (recordType): by MediaRecorder, or by CodecRecorder where MediaRecorder writes no MP4. film
    // keeps its size until the recording stops (filmFit).
    function record() {
        if (recorder) {
            recorder.stop();
            return;
        }
        if (!raw.width) return;
        recordLabel();
        const as = recordAs;
        film.width = as.film ? as.film.width : raw.width;  // (what the encoder takes: shown fits in it, averaged)
        film.height = as.film ? as.film.height : raw.height;
        flat = as.ext !== 'webm';
        chunks = [];
        shownMake({invert: inverted(), clear, light});  // (the screen in its look: what a recording takes)
        try {
            if (as.via === 'codecs') {
                recorder = new CodecRecorder(film, as.codec, blob => {
                    stopped();
                    if (blob) save(blob, 'mp4');
                    else {  // (the encoder refused, or failed at once: the next choice, or WebM)
                        failedFilms.add(JSON.stringify(as.film));
                        probeH264(raw.width, raw.height, true);
                    }
                }, as.film);
            } else {
                const rec = new MediaRecorder(film.captureStream(15), as.mime ? {mimeType: as.mime} : undefined);
                rec.ondataavailable = e => { if (e.data && e.data.size) chunks.push(e.data); };
                rec.onstop = () => {
                    const type = rec.mimeType || as.mime || 'video/webm';
                    stopped();
                    save(new Blob(chunks, {type}), as.ext || (type.indexOf('mp4') >= 0 ? 'mp4' : 'webm'));
                };
                recorder = rec;
            }
        } catch (e) {
            recorder = null;
            flat = false;
            unfilm();
            return;
        }
        filmAll();  // (CodecRecorder's first frame)
        if (recorder.start) recorder.start(1000);
        recordLabel();
    }
    function stopped() {
        recorder = null;
        flat = false;
        recordLabel();
        unfilm();
    }
    // Recording over: shown and film, each of the screen's size or near it, given back (#616).
    function unfilm() {
        shown.width = shown.height = film.width = film.height = 0;
        shownLook = null;
        filmPen = null;
    }
    function save(blob, ext) {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = 'Grimoire live view.' + ext;
        activeDocument().body.append(a);
        a.click();
        setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 1000);
    }
    // The rect of raw drawn again in shown, in its look (shownLook): as it is, inverted, or with the
    // paper made clear (each pixel the ink's color, black or inverted white, as opaque as it is
    // dark), for a video over another picture; in the front light's color (lightColor) where it is
    // light. In the pixels themselves, so a recording has them as they show. Only while recording.
    function repaint(x, y, w, h) {
        if (!w || !h || !shownLook || shown.width !== raw.width || shown.height !== raw.height) return;
        if (plainLook(shownLook)) {
            shownCtx.clearRect(x, y, w, h);
            shownCtx.drawImage(raw, x, y, w, h, x, y, w, h);
            return;
        }
        if (byBrowser) {
            try {
                layLook(shownCtx, raw, shownLook, {x, y, w, h});
                return;
            } catch (e) { byBrowser = false; }
        }
        const img = rawCtx.getImageData(x, y, w, h), p = img.data, px = new Uint32Array(p.buffer, p.byteOffset, w * h);
        for (let i = 0; i < px.length; i++) px[i] = shownTable[p[i * 4]];
        shownCtx.putImageData(img, x, y);
    }
    // shown made whole again in the look as it stands, and film with it: when a recording starts, and
    // after a look changed once no slider is held (#616: a drag's steps leave it as it was, and it
    // catches up once, when the pointer lets go). Only while recording, and only when its look is
    // not the one shown is in already (force: whatever it is in, as at a new screen).
    function shownCatchUp(force) {
        if (!filming() || held || !raw.width) return;
        const want = {invert: inverted(), clear, light};
        if (!force && shownLook && shownLook.invert === want.invert && shownLook.clear === want.clear &&
            shownLook.light.join() === want.light.join() && shown.width === raw.width && shown.height === raw.height) return;
        shownMake(want);
        filmAll();
    }
    function shownMake(want) {
        if (shown.width !== raw.width || shown.height !== raw.height) {
            shown.width = raw.width;
            shown.height = raw.height;
        }
        shownLook = want;
        lookTable(want, shownTable);
        repaint(0, 0, raw.width, raw.height);
    }
    // A rect of raw made again from the page and the layers that show over it, then shown where the
    // picture is (presentSoon) and in a recording (repaint, filmShown).
    function compose(x, y, w, h) {
        const x0 = Math.max(0, Math.floor(x)), y0 = Math.max(0, Math.floor(y));
        const x1 = Math.min(raw.width, Math.ceil(x + w)), y1 = Math.min(raw.height, Math.ceil(y + h));
        if (x1 <= x0 || y1 <= y0) return;
        rawCtx.drawImage(page, x0, y0, x1 - x0, y1 - y0, x0, y0, x1 - x0, y1 - y0);
        layers.forEach((l, i) => {
            if (!layerOn[i] || !l.w || !l.bmp) return;
            const ix0 = Math.max(x0, l.x), iy0 = Math.max(y0, l.y), ix1 = Math.min(x1, l.x + l.w), iy1 = Math.min(y1, l.y + l.h);
            if (ix1 > ix0 && iy1 > iy0) rawCtx.drawImage(l.bmp, ix0 - l.x, iy0 - l.y, ix1 - ix0, iy1 - iy0, ix0, iy0, ix1 - ix0, iy1 - iy0);
        });
        presentSoon(x0, y0, x1 - x0, y1 - y0);
        if (filming()) {
            repaint(x0, y0, x1 - x0, y1 - y0);
            filmShown(x0, y0, x1 - x0, y1 - y0);
        }
    }
    // The toast goes with any state but awake, as the pen does: the Kindle's sleep screen has none, and
    // one over the pairing card is never shown. (Awake again, the stream says whether one is up.)
    function dropToast() {
        const l = layers[TOAST], {x, y, w, h} = l;
        if (!w) return;
        if (l.bmp && l.bmp.close) l.bmp.close();
        Object.assign(l, {x: 0, y: 0, w: 0, h: 0, bmp: null});
        composeSoon(x, y, w, h);
    }
    function union(a, b) {
        const x = Math.min(a.x, b.x), y = Math.min(a.y, b.y);
        return {x, y, w: Math.max(a.x + a.w, b.x + b.w) - x, h: Math.max(a.y + a.h, b.y + b.h) - y};
    }

    host.replaceChildren(rail, sizeSheet, settingsSheet, keysPanel, latency, viewport);
    setDot(DOT.color, DOT.size);
    look();
    setMonitor(monitor, false);

    // Draws the stream until it ends: 'bye' when Live view was turned off on the Kindle. l: its
    // listen(), told whenever anything comes.
    async function read(reader, l) {
        const frames = new Frames();
        let pending = [], pendingLayers = [];
        for (;;) {
            const {value, done} = await reader.read();
            l.heard = performance.now();
            if (done) return null;
            for (const {type, body} of frames.push(value)) {
                const d = new DataView(body.buffer, body.byteOffset, body.length);
                if (type === 1 && body.length >= 12) {
                    if (d.getUint16(0, true) !== 3) protocolMismatch();
                    // The picture starts again from white (a start, a turn, a new stream): no quick
                    // ink until a batch says which ink epoch it is in.
                    tileInk = batchAck = batchInk = paintedAck = paintedAckMs = paintedInk = 0;
                    const w = d.getUint16(2, true), h = d.getUint16(4, true);
                    raw.width = page.width = w;
                    raw.height = page.height = h;
                    pageCtx.fillStyle = rawCtx.fillStyle = '#fff';
                    pageCtx.fillRect(0, 0, w, h);
                    rawCtx.fillRect(0, 0, w, h);
                    pending = [];
                    pendingLayers = [];
                    for (const l of layers) {  // (a hello takes them away: each comes again)
                        if (l.bmp && l.bmp.close) l.bmp.close();
                        Object.assign(l, {x: 0, y: 0, w: 0, h: 0, bmp: null});
                    }
                    movePen(null);  // (a hello takes the pen away: the next pen frame or sample is on the new screen)
                    probeH264(w, h);
                    layout();
                    presentSoon(0, 0, w, h);
                    if (vpip.made) {
                        vpipFit(vpip.win && vpip.win.width, vpip.win && vpip.win.height);
                        if (penVideo && vpip.video && !vpip.on && !vpipShaped()) vpipDraw();  // (a turn: a frame of the new shape, so a press can float it)
                    } else vpipMake();
                    shownCatchUp(true);  // (recording: shown and film anew, of the new screen)
                    tileHellos++;
                    for (const wake of helloWaiters.splice(0)) wake();
                } else if (type === 2 && body.length > 8) {
                    const x = d.getUint16(0, true), y = d.getUint16(2, true);
                    const w = d.getUint16(4, true), h = d.getUint16(6, true);
                    pending.push(decode(body.subarray(8)).then(bmp => ({x, y, w, h, bmp})));
                } else if (type === 9 && body.length >= 10) {
                    const i = body[0], x = d.getUint16(2, true), y = d.getUint16(4, true);
                    const w = d.getUint16(6, true), h = d.getUint16(8, true);
                    if (i < layers.length)
                        pendingLayers.push(w && body.length > 10
                            ? decode(body.subarray(10)).then(bmp => ({i, x, y, w, h, bmp}))
                            : Promise.resolve({i, x: 0, y: 0, w: 0, h: 0, bmp: null}));
                } else if (type === 3) {
                    // A batch drawn whole, in order: no half-updated screen shows.
                    const tiles = await Promise.all(pending), news = await Promise.all(pendingLayers);
                    pending = [];
                    pendingLayers = [];
                    let dirty = null;
                    freeSpent();  // (a batch before this that nothing has shown)
                    for (const t of tiles) {
                        pageCtx.drawImage(t.bmp, t.x, t.y);
                        if (byBrowser) spent.push(t.bmp);
                        else if (t.bmp.close) t.bmp.close();
                        dirty = dirty ? union(dirty, t) : {x: t.x, y: t.y, w: t.w, h: t.h};
                    }
                    for (const n of news) {  // (where it was and where it is now)
                        const l = layers[n.i];
                        if (l.w) dirty = dirty ? union(dirty, l) : {x: l.x, y: l.y, w: l.w, h: l.h};
                        if (l.bmp && l.bmp.close) l.bmp.close();
                        Object.assign(l, {x: n.x, y: n.y, w: n.w, h: n.h, bmp: n.bmp});
                        if (n.w) dirty = dirty ? union(dirty, n) : {x: n.x, y: n.y, w: n.w, h: n.h};
                    }
                    // What it vouches for (none in a batch cut short: its ink epoch is 0 then), kept
                    // for the paint that shows it. A later batch of another ink epoch replaces it.
                    const ack = body.length >= 20 ? d.getUint32(8, true) : 0, at = body.length >= 20 ? d.getUint32(16, true) : 0;
                    if (at) {
                        if (at !== batchInk) batchAck = 0;
                        batchInk = at;
                        if (ack) {
                            batchAck = ack;
                            batchAckMs = d.getUint32(12, true);
                        }
                    }
                    if (dirty) composeSoon(dirty.x, dirty.y, dirty.w, dirty.h);
                    else presentSoon(0, 0, 1, 1);
                    if (unwatched()) freeSpent();
                    status(words.live, true);
                } else if (type === 6 && body.length >= 5) {
                    if (!fastConnected) movePen(readPen(body));
                } else if (type === 5 && body.length >= 1) {
                    const s = body[0];
                    const inv = body.length >= 2 ? body[1] === 1 : kindleInvert;
                    const warm = body.length >= 3 ? (body[2] === 255 ? null : body[2]) : kindleWarmth;
                    if (inv !== kindleInvert || warm !== kindleWarmth) {
                        kindleInvert = inv;
                        kindleWarmth = warm;
                        look();
                    }
                    if (s !== 0) { ink.reset(); paintSamples = []; touched.length = 0; movePen(null); dropToast(); }  // (any state but awake takes the pen and the toast away)
                    if (asleep && s !== 1) for (const other of listening) other.heard = performance.now();  // (awake: from now)
                    asleep = s === 1;
                    kindleState = s;
                    pvidCheck();
                    // (4: a password is being typed on the Kindle: the picture stays as it was, dimmed, until it is done)
                    bodies(b => b.classList.toggle('paused', s === 4));
                    if (s === 0) status(words.live, true);
                    else if (s === 1) status(words.asleep);
                    else if (s === 2) status(words.pairing);
                    else if (s === 4) status(words.paused);
                    else if (s === 3) {
                        status(words.ended);
                        return 'bye';
                    }
                }
            }
        }
    }
    const sleep = ms => new Promise(r => setTimeout(r, ms));
    // The pen stream until it ends: 'bye' when Live view was turned off on the Kindle. l: as read()'s.
    async function readFast(reader, l) {
        const frames = new Frames();
        let style = null, penState = -1;  // (penState: the last sample's, for penSoon's light)
        for (;;) {
            const {value, done} = await reader.read();
            l.heard = performance.now();
            if (done) return null;
            for (const {type, body} of frames.push(value)) {
                if (type === 1) {
                    if (body.length !== 12 || new DataView(body.buffer).getUint16(0, true) !== 3) protocolMismatch();
                    // A new ink epoch (or stream): nothing drawn before joins what comes.
                    const hd = new DataView(body.buffer);
                    penEpoch = hd.getUint32(8, true);
                    penW = hd.getUint16(2, true);
                    penH = hd.getUint16(4, true);
                    ink.reset();
                    if (paintedInk === penEpoch) ink.reconcile(paintedAck, paintedAckMs);
                    paintSamples = [];
                    touched.length = 0;
                    style = null;
                    movePen(null);
                } else if (type === 8) style = readStyle(body);
                else if (type === 7) {
                    const packet = readSamples(body);
                    if (packet.epoch !== penEpoch) continue;
                    if (packet.reset) {
                        ink.reset();
                        paintSamples = [];
                        if (paintedInk === penEpoch) ink.reconcile(paintedAck, paintedAckMs);
                    }
                    const now = performance.now();
                    let turned = false;  // (a new stroke, a gap, or the pen came, touched, lifted or went)
                    for (const sample of packet.samples) {
                        if (sample.state !== penState || (sample.flags & 12)) turned = true;
                        penState = sample.state;
                        if (ink.heard(now, sample.ms)) {
                            playout.reset();
                            paintSamples = [];
                            touched.length = 0;
                            if (paintedInk === penEpoch) ink.reconcile(paintedAck, paintedAckMs);
                            ages.reset();
                            if (debug) syncClock();
                        }
                        if (ink.accept(sample, style)) {
                            paintSamples.push(sample);
                            if (sample.state === 2) touched.push(sample.ms);
                            playout.arrive(sample.t, now, !!(sample.flags & 4), sample.state !== 0, ink.active && style.white);
                        }
                    }
                    for (const list of [paintSamples, touched]) if (list.length > 2048) list.splice(0, list.length - 2048);
                    // The dot plays out at the next frames (drawPen); a hidden tab has none, so a
                    // recording takes the newest place at once.
                    if (activeDocument().hidden) placePen(dotShown() ? ink.pen : null);
                    if (penVideo) pvidWake();
                    penSoon(!turned);
                } else if (type === 5 && body[0] !== 0) {
                    ink.reset();
                    paintSamples = [];
                    touched.length = 0;
                    movePen(null);
                    if (body[0] === 3) return 'bye';
                }
            }
        }
    }
    // The next tile hello after the n-th: the tile stream (re)connected to a Kindle that streams.
    function tileHello(n) {
        return tileHellos > n ? Promise.resolve() : new Promise(r => helloWaiters.push(r));
    }
    // The pen stream: once the tile stream has said hello, and again after it fails as run() does it
    // (from 500 ms, twice as long each time, up to 8 s). Live view off (404, which a Grimoire with no
    // /live/pen answers too) or turned off (bye) waits for the tile stream's next hello instead; no
    // longer paired (401, 403) stops it.
    (async function runFast() {
        let seen = 0;
        for (let delay = 500;;) {
            await tileHello(seen);
            let how = null;
            const ctl = controller(), l = listen(ctl);
            try {
                const r = await fetch('/live/pen', {cache: 'no-store', credentials: 'same-origin', signal: ctl ? ctl.signal : undefined});
                if (r.status === 401 || r.status === 403) { l.end(); return; }
                if (r.status === 404) how = 'gone';
                else if (r.ok && r.body) {
                    delay = 500;
                    fastConnected = true;
                    l.reader = r.body.getReader();
                    how = await readFast(l.reader, l);
                }
            } catch (e) { /* the next connection starts with a fresh stroke */ }
            listening.delete(l);
            fastConnected = false;
            ink.reset();
            ink.line.reset();  // (a new stream: its samples' line and pace are learned anew)
            playout.reset();
            paintSamples = [];
            penEpoch = 0;
            if (how === 'gone' || how === 'bye') pvidDrop();
            else if (pvid.live) pvidRest();
            movePen(null);
            if (how === 'gone' || how === 'bye') {
                seen = tileHellos;
                continue;
            }
            await sleep(delay);
            delay = Math.min(delay * 2, 8000);
        }
    })();
    (async function run() {
        for (let delay = 500;;) {
            status(words.connecting);
            let how = null;
            const ctl = controller(), l = tileStream = listen(ctl);
            try {
                const r = await fetch('/live/stream', {cache: 'no-store', credentials: 'same-origin', signal: ctl ? ctl.signal : undefined});
                if (r.status === 401 || r.status === 403) {
                    l.end();
                    location.replace('/live');  // no longer paired: the code form
                    return;
                }
                if (r.ok && r.body) {
                    delay = 500;
                    fetchLook();  // (the newest look kept, at each connection: it comes long before the first tiles are drawn)
                    l.reader = r.body.getReader();
                    how = await read(l.reader, l);
                }
            } catch (e) { /* the Kindle went to sleep, or out of reach, or the stream went quiet (hush): try again */ }
            listening.delete(l);
            if (pen) movePen(null);  // (a new stream starts without one)
            if (how === 'bye') {
                pvidDrop();
                // Live view turned off on the Kindle: see now and then whether it is back.
                await sleep(5000);
                continue;
            }
            status(words.reconnecting);
            await sleep(delay);
            delay = Math.min(delay * 2, 8000);
        }
    })();
})();
