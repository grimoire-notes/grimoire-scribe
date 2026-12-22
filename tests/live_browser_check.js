// Run the real page against small DOM/canvas stand-ins. Hold PNG decoding open to prove that
// the independent pen reader paints anyway, and only the eventual tile paint retires its ink;
// then the ink epochs in either order, the pen stream's states, Monitor mode, and how the pen
// stream retries. Then the size engine (stored sizes, keys, Ctrl+wheel), one compose a frame and
// no canvas made again for a resize that keeps the size, the rail (its sheets, fading, clicks
// that give focus back), the held eraser's renewals, picture in picture in each tier (the page's
// own view drawing nothing while it floats), and View settings' Warmth and Brightness sliders and
// the look the Kindle keeps (#604). Last, Safari (#632): the pen's video over the picture, drawn as
// the samples come, when it shows and hides, its pixels against the canvases under it, and that no
// other browser's page does anything otherwise for it; the picture drawn by the browser there (#641), against
// the loops it stands in for, that no pixel passes through the page, and what is done where it fails; and
// that a pause of the pen counts in no age.
'use strict';
const fs = require('fs'), path = require('path'), vm = require('vm');
const SOURCE = fs.readFileSync(path.join(__dirname, '../web/live.js'), 'utf8');

// Typed arrays that count the bytes the page asks for (#616): one made of a length or copied from
// another, not a view of bytes there already (a buffer).
function counted(Base, tally) {
    return class extends Base {
        constructor(a, ...rest) {
            super(a, ...rest);
            if (typeof a === 'number' || (a && typeof a === 'object' && !(a instanceof ArrayBuffer))) tally.arrays += this.byteLength;
        }
    };
}
// A page on stand-ins. respond(url) answers its fetches (a stream by default: page.readers[url]
// gets what the test pushes); timers are kept for the test to run (page.timers), intervals too
// (page.intervals). opts: storage (an object: localStorage works, kept there), window and
// document (added to theirs), globals (added to the page's), canvas (added to each canvas), video
// (added to each video), pixels (each canvas keeps the pixels putImageData puts in it, ctx.px, as
// big as the canvas was then; 'drawn': every call the page makes is drawn, raster()), source (another
// live.js's text: the one before, for the memory counts), bitmap (createImageBitmap; else each picture is
// what page.decode is given). page.frame() is an animation frame with
// the clock left as it is, page.run(ms) that long with its timers (at: when each is due; one asked by a
// timer's own work, and so on past ten, no sooner than 4 ms, as WebKit has it, unless a MessageChannel's
// message came between; page.channels: how many of those were made; opts.chain: there are none). page.tally: the bytes the page asked for by getImageData (read), createImageData
// (made) and typed arrays (arrays), as they add up.
function page(respond, opts = {}) {
    const canvases = [], raf = [], readers = {}, handlers = {}, timers = [], fetches = [], toggles = [], elements = [];
    const intervals = [], tally = {read: 0, made: 0, arrays: 0};
    // The page's clock (performance.now): each paint is a frame 100 ms later, so a sample that came
    // before it has played out (the playout holds samples back by at most 20 ms).
    let clock = 1000, nest = 0, channels = 0;
    let fullscreen = 0, focused = null;
    function element(tag) {
        const names = new Set();
        const e = {tag, style: {}, clientWidth: 192, clientHeight: 132, scrollLeft: 0, scrollTop: 0,
            clientLeft: 0, clientTop: 0, offsetLeft: 0, offsetTop: 0, offsetHeight: 20, width: 0, height: 0,
            classList: {toggle(name, on) { toggles.push([name, on]); if (on) names.add(name); else names.delete(name); },
                add(name) { names.add(name); }, remove(name) { names.delete(name); }, contains: name => names.has(name)},
            getBoundingClientRect() { return {left: 0, top: 0, width: 100, height: 100}; }, focus() { focused = e; },
            blur() { e.blurred = (e.blurred || 0) + 1; },
            contains: other => other === e, querySelector: () => null, replaceWith() {}, insertBefore() {},
            append(...n) { e.kids.push(...n); }, kids: [], remove() { e.removed = true; }, removeEventListener() {},
            replaceChildren() {}, setAttribute(k, v) { this['@' + k] = v; },
            addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); this[type] = fn; }, listeners: {}};
        elements.push(e);
        if (tag === 'canvas') {
            const ctx = {calls: [], getImageData(x, y, w, h) { ctx.calls.push(['getImageData', x, y, w, h]); tally.read += w * h * 4;
                    return {width: w, height: h, data: new Uint8ClampedArray(w * h * 4)}; },
                createImageData(w, h) { tally.made += w * h * 4; return {width: w, height: h, data: new Uint8ClampedArray(w * h * 4)}; }};
            for (const op of ['save', 'restore', 'beginPath', 'arc', 'fill', 'stroke', 'moveTo', 'lineTo', 'rect', 'clip',
                'scale', 'fillRect', 'clearRect', 'drawImage', 'putImageData']) ctx[op] = (...args) => ctx.calls.push([op, ...args]);
            if (opts.pixels) ctx.putImageData = (img, dx, dy, sx = 0, sy = 0, sw = img.width, sh = img.height) => {
                ctx.calls.push(['putImageData', img, dx, dy, sx, sy, sw, sh]);
                if (!ctx.px || ctx.px.length !== e.width * e.height * 4) ctx.px = new Uint8ClampedArray(e.width * e.height * 4);
                const iw = img.width || e.width;
                for (let y = sy; y < sy + sh; y++)
                    ctx.px.set(img.data.subarray((y * iw + sx) * 4, (y * iw + sx + sw) * 4), ((dy + y) * e.width + dx + sx) * 4);
            };
            // (opts.drawnAs: raster()'s. Without it a picture is scaled as elsewhere, and the page's loops draw it:
            // byBrowser)
            e.getContext = (kind, o) => { if (opts.pixels === 'drawn' && !ctx.raster) raster(e, ctx, Object.assign({}, opts.drawnAs || {sharp: true}, o)); return ctx; };
            e.ctx = ctx; canvases.push(e);
            // (each new size of its pixels, which clears it, counted)
            let w = 0, h = 0;
            e.sized = 0;
            Object.defineProperty(e, 'width', {get: () => w, set: v => { if (v !== w) e.sized++; w = v; }});
            Object.defineProperty(e, 'height', {get: () => h, set: v => { if (v !== h) e.sized++; h = v; }});
            Object.assign(e, opts.canvas);
        }
        if (tag === 'video') Object.assign(e, opts.video);
        return e;
    }
    const host = element('div'), body = element('body'); body.style.setProperty = () => {};
    const html = element('html');
    html.requestFullscreen = () => { fullscreen++; return Promise.resolve(); };
    const words = new Proxy({}, {get: (_, key) => String(key)});
    let decode;
    const imagePromise = new Promise(resolve => { decode = resolve; });
    function stream(url) {
        return {ok: true, status: 200, body: {getReader() {
            const pending = [], chunks = [];
            const reader = {read() { return chunks.length ? Promise.resolve(chunks.shift()) : new Promise(r => pending.push(r)); },
                push(value) { const item = {value, done: false}; if (pending.length) pending.shift()(item); else chunks.push(item); },
                end() { const item = {value: undefined, done: true}; if (pending.length) pending.shift()(item); else chunks.push(item); },
                cancel() { reader.cancelled = true; reader.end(); return Promise.resolve(); }};
            readers[url] = reader; return reader;
        }}};
    }
    const fetch = async (url, options) => {
        fetches.push(url);
        const r = respond && respond(url, clock, options);
        if (r) return r;
        if (url === '/live/keys') return {ok: true, json: async () => []};
        return stream(url);
    };
    const store = opts.storage;
    const document = Object.assign({getElementById: id => id === 'live' ? host : null, createElement: element, body, title: 'Live',
        documentElement: html, pictureInPictureEnabled: false, querySelectorAll: () => [],
        addEventListener(name, fn) { handlers['document.' + name] = fn; }}, opts.document);
    const context = {console, Uint8Array: counted(Uint8Array, tally), Uint8ClampedArray: counted(Uint8ClampedArray, tally),
        Uint32Array: counted(Uint32Array, tally), Float32Array: counted(Float32Array, tally), Float64Array: counted(Float64Array, tally),
        DataView, Blob, performance: {now: () => clock}, Promise, Math, Number, Date,
        JSON, Set, Map, Object, Array, String, document, ...opts.globals,
        window: Object.assign({GRIMOIRE_LIVE_WORDS: words, fetch, ReadableStream: function () {}, createImageBitmap: () => imagePromise,
            devicePixelRatio: 1, document}, opts.window), fetch, createImageBitmap: opts.bitmap || (() => imagePromise), innerHeight: 150, innerWidth: 800,
        localStorage: store ? {getItem: k => k in store ? store[k] : null, setItem(k, v) { store[k] = String(v); }}
            : {getItem() { throw Error('private storage'); }, setItem() { throw Error('private storage'); }},
        sessionStorage: {getItem() { throw Error('private storage'); }, setItem() { throw Error('private storage'); }},
        location: {replace() {}, reload() {}},
        requestAnimationFrame: fn => raf.push(fn), addEventListener: (name, fn) => { handlers[name] = fn; },
        setInterval: (fn, ms) => intervals.push({fn, ms}), clearTimeout() {},
        setTimeout: (fn, ms) => timers.push({fn, ms, nest: nest + 1, at: clock + (nest < 10 ? ms : Math.max(4, ms))}),
        MessageChannel: opts.chain ? undefined : function () {
            channels++;
            this.port1 = {onmessage: null};
            this.port2 = {postMessage: data => setImmediate(() => { nest = 0; this.port1.onmessage({data}); })};
        }};
    vm.runInNewContext(opts.source || SOURCE, context);
    return {canvases, raf, readers, handlers, timers, intervals, fetches, toggles, decode, elements, host, body, document, tally,
        window: context.window, get channels() { return channels; }, get focused() { return focused; }, get now() { return clock; }, get fullscreen() { return fullscreen; },
        view: canvases[3], button: label => elements.find(e => e.tag === 'button' && e.textContent === label),
        overlay: canvases[5].ctx, raw: canvases[1].ctx,
        advance(ms) { clock += ms; },
        frame() { for (const fn of raf.splice(0)) fn(clock); },
        async run(ms, each) {
            for (let i = 0; i < ms; i++) {
                clock++;
                if (each) await each(clock);
                for (const t of timers.filter(t => t.at <= clock && !t.ran)) {
                    t.ran = true;
                    nest = t.nest;
                    t.fn();
                    await turn();
                    nest = 0;
                }
                await turn();
            }
        },
        paint() { clock += 100; const batch = raf.splice(0); for (const fn of batch) fn(clock); }};
}
// The 2D calls live.js makes, drawn (in floats, so what is laid on in one canvas or in three comes out
// the same): rects, circles and round-ended lines with an antialiased edge, clips, a scale,
// source-over and destination-out, canvases and tiles (bitmaps with px) one pixel to one. And what lays a
// look on a picture (#641): copy, source-in, source-out, difference and multiply, and a picture drawn to another size
// at 'medium' as WebKit does it into a canvas in memory, each pixel the mean of what it covers, but for a side of
// more than 0.995 of the picture's, whose pixels come from the nearest one (o.sharp: both sides', as elsewhere;
// o.rough: a mean too dark by that; o.most: the pixels of the largest canvas there is, a larger one taking nothing;
// o.watch: what getImageData's bytes are given as).
function raster(e, ctx, o) {
    const calls = ctx.calls, opaque = !!(o && o.alpha === false);
    let buf = null, bw = 0, bh = 0, scale = 1, clips = [], path = [], stack = [], color = {};
    ctx.raster = () => {
        if (!buf || bw !== e.width || bh !== e.height) {
            bw = e.width; bh = e.height;
            buf = new Float32Array(bw * bh * 4);
            if (opaque) for (let i = 3; i < buf.length; i += 4) buf[i] = 255;
        }
        return buf;
    };
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over'; ctx.lineWidth = 1; ctx.fillStyle = ctx.strokeStyle = '#000'; ctx.imageSmoothingQuality = 'low'; ctx.imageSmoothingEnabled = true;
    const props = ['imageSmoothingEnabled', 'imageSmoothingQuality', 'globalAlpha', 'globalCompositeOperation', 'lineWidth', 'fillStyle', 'strokeStyle', 'lineCap', 'lineJoin'];
    const rgba = v => color[v] || (color[v] = v[0] === '#' ? [1, 3, 5].map(i => parseInt(v.length === 4 ? v[(i + 1) / 2].repeat(2) : v.slice(i, i + 2), 16)).concat(1)
        : (n => n.length < 4 ? n.concat(1) : n)(v.match(/[\d.]+/g).map(Number)));
    const seen = (x, y) => clips.every(c => {
        const n = c.rects.filter(r => x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]).length;
        return c.odd ? n & 1 : n > 0;
    });
    const lay = (i, r, g, b, a) => {  // (r, g, b, a: premultiplied, of 255)
        if (o && e.width * e.height > o.most) return;
        const p = ctx.raster(), left = 1 - a / 255, how = ctx.globalCompositeOperation;
        if (how === 'destination-out') { for (let k = 0; k < 4; k++) p[i + k] *= left; return; }
        if (how !== 'source-over') {
            const under = p[i + 3] / 255, blend = how === 'multiply' ? (s, d) => s * d / 255 : how === 'difference' ? (s, d) => Math.abs(s - d) : null;
            [r, g, b, a].forEach((v, k) => {
                if (how === 'copy') p[i + k] = v;
                else if (how === 'source-in') p[i + k] = v * under;
                else if (how === 'source-out') p[i + k] = v * (1 - under);
                else p[i + k] = v * (1 - under) + p[i + k] * left + (k === 3 ? v * under : a && under ? blend(v * 255 / a, p[i + k] / under) * a / 255 * under : 0);
            });
            return;
        }
        p[i] = r + p[i] * left; p[i + 1] = g + p[i + 1] * left; p[i + 2] = b + p[i + 2] * left; p[i + 3] = a + p[i + 3] * left;
    };
    const cover = (style, box, cov) => {
        ctx.raster();
        const [r, g, b, a] = rgba(style);
        for (let y = Math.max(0, Math.floor(box[1])); y < Math.min(bh, box[3]); y++)
            for (let x = Math.max(0, Math.floor(box[0])); x < Math.min(bw, box[2]); x++) {
                const c = Math.min(1, Math.max(0, cov(x + 0.5, y + 0.5))) * a * ctx.globalAlpha;
                if (c > 0 && seen(x + 0.5, y + 0.5)) lay((y * bw + x) * 4, r * c, g * c, b * c, 255 * c);
            }
    };
    const op = (name, fn) => { ctx[name] = (...args) => { calls.push([name, ...args]); return fn(...args); }; };
    op('save', () => { stack.push({scale, clips: clips.slice(), was: props.map(k => ctx[k])}); });
    op('restore', () => { const s = stack.pop(); scale = s.scale; clips = s.clips; props.forEach((k, i) => { ctx[k] = s.was[i]; }); });
    op('scale', k => { scale *= k; });
    op('beginPath', () => { path = []; });
    op('rect', (x, y, w, h) => { path.push({rect: [x * scale, y * scale, w * scale, h * scale]}); });
    op('clip', rule => { clips.push({odd: rule === 'evenodd', rects: path.map(p => p.rect)}); });
    op('arc', (x, y, r) => { path.push({arc: [x * scale, y * scale, r * scale]}); });
    op('moveTo', (x, y) => { path.push({line: [x * scale, y * scale]}); });
    op('lineTo', (x, y) => { path[path.length - 1].line.push(x * scale, y * scale); });
    op('fill', () => { for (const {arc: [x, y, r]} of path) cover(ctx.fillStyle, [x - r - 1, y - r - 1, x + r + 1, y + r + 1], (px, py) => r + 0.5 - Math.hypot(px - x, py - y)); });
    op('stroke', () => {
        const half = ctx.lineWidth * scale / 2;
        for (const p of path) if (p.arc) {
            const [x, y, r] = p.arc, m = r + half + 1;
            cover(ctx.strokeStyle, [x - m, y - m, x + m, y + m], (px, py) => half + 0.5 - Math.abs(Math.hypot(px - x, py - y) - r));
        } else {
            const [x0, y0, x1, y1] = p.line, dx = x1 - x0, dy = y1 - y0, l = dx * dx + dy * dy, m = half + 1;
            cover(ctx.strokeStyle, [Math.min(x0, x1) - m, Math.min(y0, y1) - m, Math.max(x0, x1) + m, Math.max(y0, y1) + m], (px, py) => {
                const t = l ? Math.min(1, Math.max(0, ((px - x0) * dx + (py - y0) * dy) / l)) : 0;
                return half + 0.5 - Math.hypot(px - x0 - t * dx, py - y0 - t * dy);
            });
        }
    });
    op('fillRect', (x, y, w, h) => cover(ctx.fillStyle, [x, y, x + w, y + h], () => 1));
    op('clearRect', (x, y, w, h) => {
        const p = ctx.raster(), x0 = Math.max(0, x);
        for (let r = Math.max(0, y); r < Math.min(bh, y + h); r++) p.fill(0, (r * bw + x0) * 4, (r * bw + Math.max(x0, Math.min(bw, x + w))) * 4);
    });
    op('drawImage', (img, ...a) => {
        const from = img.ctx ? img.ctx.raster() : img.px, iw = img.width;
        if (!from) return;  // (a tile with no pixels)
        const [sx, sy, w, h, dx, dy, dw = w, dh = h] = a.length > 4 ? a : [0, 0, iw, img.height, a[0], a[1]];
        ctx.raster();
        if (dw !== w || dh !== h) {
            const mean = ctx.imageSmoothingEnabled && ctx.imageSmoothingQuality === 'medium' && !(o && o.sharp);
            const reach = (n, m, i) => mean && (m >= n || m / n <= 0.995) ? [i * n / m, (i + 1) * n / m] : [Math.floor((i + 0.5) * n / m), Math.floor((i + 0.5) * n / m) + 1];
            for (let y = 0; y < dh; y++) for (let x = 0; x < dw; x++) {
                if (!seen(dx + x + 0.5, dy + y + 0.5)) continue;
                const [x0, x1] = reach(w, dw, x), [y0, y1] = reach(h, dh, y), sum = [0, 0, 0, 0];
                for (let r = Math.floor(y0); r < y1; r++) for (let c = Math.floor(x0); c < x1; c++) {
                    const part = (Math.min(x1, c + 1) - Math.max(x0, c)) * (Math.min(y1, r + 1) - Math.max(y0, r)) / ((x1 - x0) * (y1 - y0));
                    for (let k = 0; k < 4; k++) sum[k] += from[((sy + r) * iw + sx + c) * 4 + k] * part;
                }
                lay(((dy + y) * bw + dx + x) * 4, ...sum.map((v, k) => k < 3 ? Math.max(0, v - (mean && o.rough || 0)) : v));
            }
            return;
        }
        for (let y = Math.max(0, dy); y < Math.min(bh, dy + h); y++) for (let x = Math.max(0, dx); x < Math.min(bw, dx + w); x++) {
            const i = ((sy + y - dy) * iw + sx + x - dx) * 4, k = ctx.globalAlpha;
            if ((from[i + 3] || !/^source-over|^destination-out/.test(ctx.globalCompositeOperation)) && seen(x + 0.5, y + 0.5)) lay((y * bw + x) * 4, from[i] * k, from[i + 1] * k, from[i + 2] * k, from[i + 3] * k);
        }
    });
    op('putImageData', (img, dx, dy, sx = 0, sy = 0, sw = img.width, sh = img.height) => {
        const p = ctx.raster(), data = img.data.whole || img.data;
        for (let y = sy; y < sy + sh; y++) for (let x = sx; x < sx + sw; x++) {
            const i = (y * img.width + x) * 4, j = ((dy + y) * bw + dx + x) * 4, a = data[i + 3] / 255;
            for (let k = 0; k < 3; k++) p[j + k] = data[i + k] * a;
            p[j + 3] = data[i + 3];
        }
    });
    ctx.getImageData = (x, y, w, h) => {
        calls.push(['getImageData', x, y, w, h]);
        const p = ctx.raster(), data = new Uint8ClampedArray(w * h * 4);
        for (let r = 0; r < h; r++) for (let c = 0; c < w; c++) {
            const i = ((y + r) * bw + x + c) * 4, j = (r * w + c) * 4, a = p[i + 3] / 255;
            for (let k = 0; k < 3; k++) data[j + k] = a ? p[i + k] / a : 0;
            data[j + 3] = p[i + 3];
        }
        return {width: w, height: h, data: o && o.watch ? o.watch(data) : data};
    };
}
// Canvases laid one over the other as the browser shows them, and the largest difference of a
// channel between that and one canvas (its own pixels).
function stacked(list) {
    const out = Float32Array.from(list[0].ctx.raster());
    for (const c of list.slice(1)) {
        const p = c.ctx.raster();
        for (let i = 0; i < out.length; i += 4) for (let k = 0, left = 1 - p[i + 3] / 255; k < 4; k++) out[i + k] = p[i + k] + out[i + k] * left;
    }
    return out;
}
function worstDrawn(a, b) {
    let m = a.length === b.length ? 0 : 255;
    for (let i = 0; i < a.length; i++) m = Math.max(m, Math.abs(a[i] - b[i]));
    return m;
}
const turn = () => new Promise(resolve => setImmediate(resolve));
const frame = (type, payload) => {
    const out = new Uint8Array(payload.length + 5), d = new DataView(out.buffer);
    d.setUint32(0, payload.length + 1, true); out[4] = type; out.set(payload, 5); return out;
};
function hello(epoch) {
    const p = new Uint8Array(12), d = new DataView(p.buffer);
    [3, 100, 100, 64].forEach((v, i) => d.setUint16(i * 2, v, true)); d.setUint32(8, epoch, true);
    return frame(1, p);
}
// A hello of a w x h screen, and a tile of a rect of it (its PNG is the stand-in's, decoded alike).
function helloOf(w, h, epoch = 1) {
    const p = new Uint8Array(12), d = new DataView(p.buffer);
    [3, w, h, 64].forEach((v, i) => d.setUint16(i * 2, v, true)); d.setUint32(8, epoch, true);
    return frame(1, p);
}
function tileOf(x, y, w, h) {
    const b = new Uint8Array(9), d = new DataView(b.buffer);
    [x, y, w, h].forEach((v, i) => d.setUint16(i * 2, v, true));
    return frame(2, b);
}
function batch(ack, ink, ms = 100) {
    const p = new Uint8Array(20), d = new DataView(p.buffer);
    d.setUint32(8, ack, true); d.setUint32(12, ms, true); d.setUint32(16, ink, true);
    return frame(3, p);
}
const style = (() => {
    const p = new Uint8Array(64), d = new DataView(p.buffer); p[0] = 1;
    [2, 8, 0, 1, 1, 1, 1].forEach((v, i) => d.setFloat32(4 + i * 4, v, true));
    [0, 0, 100, 100, 90, 0, 10, 20].forEach((v, i) => d.setInt32(32 + i * 4, v, true));
    return frame(8, p);
})();
function sample(id, x, flags, epoch = 1, ms = 100, reset = false) {
    const p = new Uint8Array(28), d = new DataView(p.buffer);
    d.setUint32(0, epoch, true); d.setUint32(4, Number(reset), true);
    d.setUint32(8, id, true); d.setUint32(12, ms, true);
    d.setUint16(16, x, true); d.setUint16(18, 40, true); d.setUint16(20, 32768, true);
    p[24] = 2; p[25] = flags; return frame(7, p);
}
// A putImageData of a 100 x 100 screen's whole picture (into the view at the screen's size).
const whole = c => c[0] === 'putImageData' && c.slice(2).join() === '0,0,0,0,100,100';
// What the overlay shows once the frame is painted: what was drawn on it after its last clear (a
// paint can draw it more than once).
const shownCalls = o => o.calls.slice(o.calls.map(c => c[0]).lastIndexOf('clearRect') + 1);
const has = (o, op) => shownCalls(o).some(c => c[0] === op);
const inks = o => has(o, 'fill') || has(o, 'stroke');

// #616's reference: the look as it was laid on before it (web/live.js 2.4's repaint(), here whole
// and unchanged): raw's pixels (opaque gray, as the tiles are) drawn again in shown, as they are
// where the look is plain, else in the light (look.light), inverted (look.invert), or with the paper
// made clear (look.clear: each pixel the ink's color, black or the light while inverted, as opaque
// as it is dark). Then shown in a dw x dh canvas as before (averageInto): a copy at the screen's
// size, else each pixel the alpha-weighted mean of what it covers (areaAverage, unchanged).
const {areaAverage, grayAverage, lookRect, lookTable, shade, INK_LEVEL, BAND} = require('../web/live.js');
function oldRepaint(src, look) {
    const p = Uint8ClampedArray.from(src), inv = look.invert, [r, g, b] = look.light;
    if (!look.clear && !inv && r === 255 && g === 255 && b === 255) return p;  // (drawImage: a copy)
    for (let i = 0; i < p.length; i += 4) {
        const dark = 255 - p[i], lit = (inv ? dark : p[i]) / 255;
        if (look.clear) {
            if (inv) {
                p[i] = r;
                p[i + 1] = g;
                p[i + 2] = b;
            } else {
                p[i] = p[i + 1] = p[i + 2] = 0;
            }
            p[i + 3] = dark;
        } else {
            p[i] = r * lit;
            p[i + 1] = g * lit;
            p[i + 2] = b * lit;
        }
    }
    return p;
}
function oldShow(shown, sw, sh, dw, dh) {
    if (dw === sw && dh === sh) return shown;
    return areaAverage(rectOf(shown, sw), sw, sh, dw, dh, {x: 0, y: 0, w: sw, h: sh}, null).data;
}
// read(x, y, w, h) of a picture sw wide: its rect, as getImageData gives it.
function rectOf(p, sw) {
    return (x, y, w, h) => {
        const o = new Uint8ClampedArray(w * h * 4);
        for (let r = 0; r < h; r++) o.set(p.subarray(((y + r) * sw + x) * 4, ((y + r) * sw + x + w) * 4), r * w * 4);
        return o;
    };
}
// The page's path since #616, its pure parts: raw's levels averaged to dw x dh, the look laid on.
function newShow(src, sw, sh, dw, dh, look) {
    const plane = new Uint8ClampedArray(dw * dh), px = new Uint32Array(dw * dh);
    grayAverage(rectOf(src, sw), sw, sh, dw, dh, {x: 0, y: 0, w: sw, h: sh}, plane);
    lookRect(plane, dw, lookTable(look), px, 0, 0, dw, dh);
    return new Uint8ClampedArray(px.buffer);
}
// The largest difference of a channel between two pictures; a pixel with no alpha in both has no
// color (a canvas keeps its pixels premultiplied).
function worst(a, b) {
    let m = 0;
    for (let i = 0; i < a.length; i += 4)
        for (let c = a[i + 3] || b[i + 3] ? 0 : 3; c < 4; c++) m = Math.max(m, Math.abs(a[i + c] - b[i + c]));
    return m;
}
// top ([r, g, b, alpha 0..1]: the quick ink) over each pixel of a and of b, as the browser lays one
// canvas over another (source-over), and the largest difference that leaves; under: a and b over
// it instead (video PiP's picture over its fill: a video has no transparency).
function worstOver(a, b, top, under) {
    let m = 0;
    const lay = (t, p, i) => {
        const ta = t[3], pa = p[i + 3] / 255, oa = ta + pa * (1 - ta);
        return oa ? [0, 1, 2].map(c => Math.round((t[c] * ta + p[i + c] * pa * (1 - ta)) / oa)).concat(Math.round(oa * 255)) : [0, 0, 0, 0];
    };
    for (let i = 0; i < a.length; i += 4) {
        const x = under ? lay([a[i], a[i + 1], a[i + 2], a[i + 3] / 255], under, 0) : lay(top, a, i);
        const y = under ? lay([b[i], b[i + 1], b[i + 2], b[i + 3] / 255], under, 0) : lay(top, b, i);
        for (let c = 0; c < 4; c++) m = Math.max(m, Math.abs(x[c] - y[c]));
    }
    return m;
}
// A W x H screen in the Kindle's grays (opaque, as raw is): paper, 1 px ruling every 23 rows and a
// margin line, a checkerboard of ink and paper and an ordered dither of four grays, a ramp through
// every level, and gray ink: a pen's 2 px line, a pencil's 1 px line, a highlighter's band.
function screenOf(W, H) {
    const p = new Uint8ClampedArray(W * H * 4);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
        let v = 255;
        if (y % 23 === 7) v = 205;
        if (x === 41) v = 150;
        if (x >= 60 && x < 140 && y >= 50 && y < 130) v = (x + y) & 1 ? 0 : 255;
        if (x >= 150 && x < 230 && y >= 50 && y < 130) v = [0, 170, 85, 255][(x & 1) + 2 * (y & 1)];
        if (y >= 140 && y < 160) v = Math.min(255, Math.max(0, x - 70));
        if (Math.abs(y - 200 - x / 2) < 1) v = 38;
        if (Math.abs(y - 330 - Math.round(20 * Math.sin(x / 17))) < 0.5) v = 12;
        if (y >= 400 && y < 418 && x >= 30 && x < 300) v = Math.min(v, 110);
        const i = (y * W + x) * 4;
        p[i] = p[i + 1] = p[i + 2] = v;
        p[i + 3] = 255;
    }
    return p;
}
// What the page asks for (#616) on a 1920 x 2560 screen at Fit in a 1440 x 900 window at two
// device pixels a CSS pixel (a 1302 x 1736 view): bytes by getImageData (read), createImageData
// (made) and typed arrays (arrays), in one step of a Warmth drag and in one page turn (a tile over
// the whole screen), each the second of two (the first makes what is kept), and all until the
// first hello's picture is drawn (first). source: another live.js's text (the one before #616, for
// the table its pull request has), else this one.
async function memory(source) {
    const q = page(null, {source, window: {devicePixelRatio: 2}});
    const vp = q.elements.find(e => e.className === 'viewport');
    vp.clientWidth = 1440;
    vp.clientHeight = 900;
    await turn();
    const t = q.readers['/live/stream'];
    t.push(helloOf(1920, 2560)); t.push(frame(5, new Uint8Array([0, 0, 255]))); await turn(); q.paint();
    const first = Object.assign({}, q.tally);
    q.decode({close() {}});
    const measure = async act => {
        const was = Object.assign({}, q.tally);
        await act();
        return {read: q.tally.read - was.read, made: q.tally.made - was.made, arrays: q.tally.arrays - was.arrays};
    };
    const pageTurn = async () => { t.push(tileOf(0, 0, 1920, 2560)); t.push(batch(0, 1)); for (let i = 0; i < 4; i++) await turn(); q.paint(); };
    const warmth = q.elements.find(e => e.tag === 'input' && e.max === '24');
    let level = 12;
    const step = async () => { warmth.listeners.pointerdown[0]({}); warmth.value = String(--level); warmth.input(); q.paint(); };
    await measure(pageTurn);
    const turned = await measure(pageTurn);
    await measure(step);
    const stepped = await measure(step);
    return {view: [q.view.width, q.view.height], first, turn: turned, step: stepped};
}

// Safari (#632). The browsers' names, as they give them; a page in one of them, its canvas captures,
// videos and their presented frames stand-ins: q.sent, each frame asked of a capture ({at, canvas});
// q.pen, the pen's video, on; q.present(meta), the browser presents the last frame sent of it (at
// the size and the time it was drawn, but for meta); q.go(ms, each), that long with an animation frame
// every 16 ms, each after the presented frames as the browser does it (after(now): then). o.lag: a frame is
// presented that long after it was taken, not at once.
const SAFARI = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Safari/605.1.15';
const OTHERS = {
    Chrome: ['Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/156.0.0.0 Safari/537.36', 'Google Inc.'],
    Electron: ['Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) app/3.3.8 Chrome/152.0.7977.4 Electron/45.1.0 Safari/537.36', 'Google Inc.'],
    Firefox: ['Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:161.0) Gecko/20100101 Firefox/161.0', ''],
    'Firefox under Safari\'s name': [SAFARI, ''],
    'no name': ['', '']};
function mediaPage(ua, o = {}) {
    const sent = [], videos = [];
    const q = page(o.respond || null, {source: o.source, chain: o.chain, pixels: o.pixels, storage: o.storage, globals: o.globals, bitmap: o.bitmap, drawnAs: o.drawnAs,
        window: Object.assign({navigator: {userAgent: ua, vendor: o.vendor === undefined ? 'Apple Computer, Inc.' : o.vendor}, devicePixelRatio: o.ratio || 1,
            HTMLCanvasElement: {prototype: {captureStream() {}}},
            HTMLVideoElement: {prototype: Object.assign({requestVideoFrameCallback() {}}, o.pip ? {requestPictureInPicture() {}} : {})}}, o.window),
        document: Object.assign({pictureInPictureEnabled: !!o.pip, pictureInPictureElement: null, hidden: false}, o.document),
        canvas: Object.assign({captureStream(fps) {
            const canvas = this;
            const track = {fps, requestFrame() { sent.push({at: q.now, canvas, dot: q.dot && q.dot(canvas)}); }, stop() { this.stopped = true; }};
            if (o.old) delete track.requestFrame;
            return {canvas, track, getVideoTracks: () => [track]};
        }}, o.canvas),
        video: Object.assign({play() { this.plays = (this.plays || 0) + 1; return o.refuse && this.className === 'penvideo' ? Promise.reject(new Error('refused')) : Promise.resolve(); },
            requestVideoFrameCallback(fn) { (this.asks = this.asks || []).push(fn); },
            requestPictureInPicture() { videos.push(q.now); return Promise.resolve(o.pip); }}, o.video)});
    Object.assign(q, {sent, floated: videos, now0: 0});
    Object.defineProperty(q, 'pen', {get: () => q.elements.find(e => e.className === 'penvideo' && !e.removed)});
    Object.defineProperty(q, 'on', {get: () => !!q.pen && q.pen.classList.contains('shown')});
    q.of = canvas => sent.filter(f => f.canvas === canvas);
    q.present = (meta = {}) => {
        const v = q.pen;
        if (!v || !v.asks || !v.asks.length || !v.srcObject) return false;
        const c = v.srcObject.canvas, last = q.of(c).filter(f => !(f.at > q.now - o.lag)).pop();
        if (o.lag !== undefined && (!last || last === q.shown)) return false;
        q.shown = last;  // (the frame the video has: its canvas may be ahead)
        for (const fn of v.asks.splice(0)) fn(q.now, Object.assign({width: c.width, height: c.height, captureTime: last && last.at}, meta));
        return true;
    };
    q.go = (ms, each, after) => q.run(ms, async now => {
        if (each) await each(now);
        if (now % 16 || q.document.hidden) return;
        await turn();
        if (!q.stuck) q.present();
        q.frame();
        if (after) { await turn(); await after(now); }
    });
    return q;
}
// Pen samples ({t: ms on the Kindle's clock, x, y, state, down, gap}) as one packet; a style.
function packet(list, epoch = 1) {
    const p = new Uint8Array(8 + 20 * list.length), d = new DataView(p.buffer);
    d.setUint32(0, epoch, true);
    list.forEach((s, i) => {
        const at = 8 + 20 * i, state = s.state === undefined ? 2 : s.state;
        d.setUint32(at, s.t * 1000, true); d.setUint32(at + 4, s.t, true);
        d.setUint16(at + 8, s.x, true); d.setUint16(at + 10, s.y, true); d.setUint16(at + 12, 32768, true);
        p[at + 16] = state;
        p[at + 17] = (state === 2 ? 16 : 0) | (s.down ? 4 : 0) | (s.gap ? 8 : 0);
    });
    return frame(7, p);
}
function styleOf(tool, opacity, w, h, exclude = [0, 0, 20, h]) {
    const p = new Uint8Array(64), d = new DataView(p.buffer);
    p[0] = 1; p[1] = tool;
    [3, 9, 0, 1, 1, opacity, opacity].forEach((v, i) => d.setFloat32(4 + i * 4, v, true));
    [0, 0, w, h, ...exclude].forEach((v, i) => d.setInt32(32 + i * 4, v, true));
    return frame(8, p);
}
// The page at a 240 x 320 screen in a room where Fit shows it at 90 x 120 CSS pixels of two device
// pixels each (a 180 x 240 view; o.tall 149, the room's height: 87 x 117, whose sides are rounded and so
// 0.725 and 0.731 of the screen's; o.wide 182, its width), its picture screenOf's, both streams up; q.t: the Kindle's
// clock less the page's (a sample's t is q.now + q.t when it is sent at once).
const SW = 240, SH = 320;
async function writing(ua, o = {}) {
    const q = mediaPage(ua, Object.assign({ratio: 2}, o));
    const vp = q.elements.find(e => e.className === 'viewport');
    vp.clientWidth = o.wide || 182;
    vp.clientHeight = o.tall || 152;
    await turn();
    q.tiles = q.readers['/live/stream'];
    q.tiles.push(helloOf(SW, SH)); await turn();
    q.tiles.push(frame(5, new Uint8Array([0, 0, 255])));
    q.decode({px: screenOf(SW, SH), width: SW, height: SH, close() {}});
    q.tiles.push(tileOf(0, 0, SW, SH)); q.tiles.push(batch(0, 1));
    for (let i = 0; i < 6; i++) await turn();
    q.fast = q.readers['/live/pen'];
    q.fast.push(helloOf(SW, SH)); q.fast.push(styleOf(0, 1, SW, SH));
    await q.go(40);
    q.t = 5000;
    q.at = (x, y, more) => Object.assign({t: q.now + q.t, x, y}, more);
    q.near = async (n = 1) => { for (let i = 0; i < n; i++) { q.fast.push(packet([q.at(60, 60 + i, {state: 1})])); await turn(); await q.run(4); } };
    q.off = async () => { q.fast.push(packet([q.at(60, 60, {state: 0})])); await turn(); };
    // The pen's video up and showing, the pen hovering.
    q.up = async () => { let n = 0; await q.go(64, async now => { if (now % 4 === 0) { q.fast.push(packet([q.at(60 + n++ % 9, 60, {state: 1})])); await turn(); } }); };
    return q;
}
// Something of everything the page draws, from a script: strokes and hovering at a sample every 4 ms
// in uneven packets, a highlighter, white ink, tiles that retire the ink, a look step, a zoom and back,
// the dot's size, the toolbar's switch, video PiP floated (the tab hidden for a while) and brought back, a pen that goes. after:
// after every animation frame.
async function script(q, after) {
    const wait = [];
    let n = 0, wx = 40, acked = 0;
    const warmth = q.elements.find(e => e.tag === 'input' && e.max === '24');
    await q.go(900, async now => {
        const i = n++;
        if (i === 200) q.fast.push(styleOf(4, 0.4, SW, SH));
        if (i === 330) q.fast.push(styleOf(3, 1, SW, SH));
        if (i === 420) q.fast.push(styleOf(0, 0.8, SW, SH));
        if (i % 4 === 0 && i < 800) {
            const touching = i % 200 > 40 && i % 200 < 180;
            wx = 40 + (i * 1.7) % 170;
            wait.push(q.at(Math.round(wx), Math.round(120 + 60 * Math.sin(i / 23)), {state: touching ? 2 : 1, down: touching && i % 200 === 44}));
        }
        if (i === 800) wait.push(q.at(100, 100, {state: 0}));
        if (wait.length && (i % 7 === 0 || i % 11 === 3 || i >= 800)) { const s = wait.splice(0); acked = s[0].t; q.fast.push(packet(s)); }
        if (i % 33 === 32) { q.tiles.push(tileOf((i * 3) % 170, (i * 5) % 250, 50, 40)); q.tiles.push(batch((acked - 30) * 1000, 1, acked - 30)); }
        if (i === 250) { warmth.listeners.pointerdown[0]({}); warmth.value = '3'; warmth.input(); }
        if (i === 260) q.handlers['document.pointerup']({});
        if (i === 300) q.elements.find(e => e.title === 'smaller (-)').click();
        if (i === 360) q.handlers.keydown({key: '0'});
        if (i === 380) { const e = q.elements.find(e => e.tag === 'select'); e.value = 'large'; e.change(); }
        if (i === 400) q.elements.find(e => e.textContent === 'toolbar').click();
        if (i === 500 && q.pip) q.pip();
        if ((i === 560 || i === 620) && q.pip) q.document.hidden = i === 560;
        if (i === 640 && q.pip) q.pip.back();
        await turn(); await turn();
    }, after);
}
// What the page asked of the browser in that script, in words: every canvas call (a canvas by its
// number, pixels by their size), each canvas's sizes, its pixels at the end; the timers, the frames of the captures, the
// elements, and the bytes made.
async function transcript(source, ua, vendor) {
    const win = {width: 60, height: 80, addEventListener() {}};
    const q = await writing(ua, {source, vendor, pixels: 'drawn', pip: win});
    const button = q.button('pictureInPicture');
    q.pip = () => button.click();
    q.pip.back = () => q.elements.find(e => e.className === 'pipvideo' || e.classList.contains('shaped')).leavepictureinpicture();
    await script(q);
    const word = v => v && v.ctx ? 'canvas ' + q.canvases.indexOf(v) : v && v.data ? 'pixels ' + v.data.length : typeof v === 'object' ? 'tile' : String(v);
    return q.canvases.map((c, i) => 'canvas ' + i + ' ' + c.width + ' x ' + c.height + ' sized ' + c.sized + ' ' + Array.from(c.ctx.raster ? c.ctx.raster() : []).reduce((a, v) => (a * 31 + Math.round(v * 8)) % 1e9, 7))
        .concat(...q.canvases.map((c, i) => c.ctx.calls.map((k, n) => i + '.' + n + ' ' + k.map(word).join(' '))),
            q.timers.map(t => 'timer ' + t.ms + ' at ' + t.at), q.sent.map(f => 'frame ' + f.at + ' of ' + q.canvases.indexOf(f.canvas)),
            ['elements ' + q.elements.length, 'message channels ' + q.channels, 'bytes ' + JSON.stringify(q.tally), 'frames waiting ' + q.raf.length]);
}
// This live.js with the switch (penVideo) off whatever the browser.
const SWITCHED_OFF = SOURCE.replace('const penVideo = penVideoIn(window, framesOnRequest);', 'const penVideo = false;');
if (SWITCHED_OFF === SOURCE) throw new Error('live_browser_check: penVideo not found');
// A live.js with nothing of the playout but its place: what has come shows at the next draw, and nothing is
// awaited. For comparisons of all the rest: where the draws come at other times (with the pen's video and
// without), and with a live.js from before it chose its hold by cost (#635).
function plainPlayout(source) {
    const plain = source.replace('playout = new Playout();', `playout = {delay: 0, held() { return 0; }, reach: 0, newest: Infinity, reset() { this.newest = Infinity; }, arrive(t) { this.newest = t; },
        clock() { return this.newest; }, all() {}, waiting() { return false; }};`);
    if (plain === source) throw new Error('live_browser_check: the playout not found');
    return plain;
}
const firstOff = (a, b) => { const i = a.findIndex((l, n) => l !== b[n]); return i < 0 && a.length === b.length ? '' : ' (' + (a[i] || 'end') + ' / ' + (b[i] || 'end') + ')'; };

async function safariChecks(ok) {
    const {FastInk, Playout, readStyle, readSamples} = require('../web/live.js');
    // When it is made, what it is, and that it is drawn before any animation frame.
    {
        const q = await writing(SAFARI);
        ok('pen video: nothing of it before the pen comes, no timer and no frame sent', !q.pen && q.sent.length === 0 && q.timers.every(t => t.ran));
        const made = q.canvases.length, frames = q.raf.length;
        q.fast.push(packet([q.at(60, 60, {state: 1})]));
        await turn();
        const v = q.pen, stage = q.elements.find(e => e.className === 'stage'), out = v && v.srcObject.canvas;
        ok('pen video: made as the pen comes, last in the picture, one canvas of the view\'s size and no other',
            !!v && stage.kids[stage.kids.length - 1] === v && out.width === 180 && out.height === 240 && q.canvases.length === made + 1 && v.srcObject.track.fps === 0);
        ok('pen video: over the view exactly, muted, inline, no controls, hidden from screen readers, not offered to float or to play elsewhere',
            v.style.cssText === q.canvases[4].style.cssText && v.muted && v.playsInline && v.autoplay && !v.controls && v['@aria-hidden'] === 'true' &&
            v.disablePictureInPicture && v.disableRemotePlayback);
        ok('pen video: drawn and sent once the read is done with, before any animation frame', q.sent.length === 1 && q.sent[0].at === q.now && q.raf.length >= frames &&
            out.ctx.calls.some(c => c[0] === 'arc'));
        ok('pen video: not shown before a frame of it is', !q.on);
        q.present({width: 90, height: 120});
        ok('pen video: nor for a frame of another size', !q.on);
        await q.run(5);
        q.fast.push(packet([q.at(64, 60, {state: 1})])); await turn();
        q.present({captureTime: q.sent[0].at - 20});
        ok('pen video: nor for one drawn before', !q.on);
        await q.run(5);
        q.fast.push(packet([q.at(68, 60, {state: 1})])); await turn();
        q.present();
        ok('pen video: shown once its own frame is presented', q.on);
    }
    // Nor with a frame in the look of before.
    {
        const q = await writing(SAFARI);
        q.fast.push(packet([q.at(60, 60, {state: 1})])); await turn();
        const n = q.sent.length;
        q.button('invert').click(); await turn();
        q.present();
        const early = q.on, same = q.sent.length === n;
        await q.near(2); q.present();
        ok('pen video: a look chosen after a frame was sent: that one does not bring it up, the next does', same && !early && q.on);
    }
    // Where the browser gives no time with a frame: the second one presented.
    {
        const q = await writing(SAFARI);
        await q.near(2); q.present({captureTime: undefined});
        const one = q.on;
        await q.near(2); q.present({captureTime: undefined});
        ok('pen video: with no time on the frames, shown at the second one presented', !one && q.on);
    }
    // It never takes the pen back, or the picture: the pen moves 1 px in 2 ms, or holds still; the page's first frame
    // of the video (its play(), or its drawing) takes a while, and so may a later one; each is presented a while after it
    // is sent. What shows at each update is the frame the video has, or what the canvases had by then.
    {
        const seen = {back: 0, old: 0, up: 0, updates: 0};
        for (const [play, draw, lag, ends, still] of [[118, 0, 0, 1], [118, 0, 6, 1], [40, 0, 3, 1], [12, 0, 0, 1], [0, 118, 6, 1], [0, 40, 0, 1], [0, 12, 3, 1], [0, 12, 11, 9],
            [0, 3, 0, 1], [0, 0, 12, 1], [0, 30, 5, 3], [0, 22, 0, 7],
            [118, 0, 0, 1, true], [0, 40, 0, 1, true], [0, 12, 0, 1, true], [0, 12, 3, 1, true]]) {
            let q = null, plays = 0, frames = 0;
            const page0 = {px: new Uint8ClampedArray(SW * SH * 4).fill(255), width: SW, height: SH, close() {}};
            q = await writing(SAFARI, {pixels: 'drawn', lag, video: {play() { if (this.className === 'penvideo' && !plays++) q.advance(play); return Promise.resolve(); }}});
            const level = c => c.ctx.raster()[(200 * c.width + 120) * 4];  // (a pixel of the picture the pen is never near)
            const place = c => { const a = c.ctx.calls.findLast(k => k[0] === 'arc'); return a ? a[1] / 0.75 - 0.5 : -1; };
            q.dot = c => ({x: place(c), level: level(c)});
            const t0 = q.now, sample = t => ({t: t + q.t, x: still ? 60 : Math.round(20 + (t - t0) * 0.5), y: 40, state: 1});
            let from = t0 - 4, screen = {x: -1, level: -1}, changedAt = 0, want = level(q.view);
            const [view, dots] = [q.view, q.canvases[4]];
            await q.run(300, async () => {
                const list = [];
                for (let t = from + 4; t <= q.now; from = t, t += 4) list.push(sample(t));
                if (list.length) { q.fast.push(packet(list)); await turn(); }
                const c = q.pen && q.pen.srcObject.canvas.ctx;
                if (c && !c.slow) {
                    const put = c.putImageData;
                    c.slow = c.putImageData = (...a) => { if (++frames % 20 === ends) q.advance(draw); return put(...a); };
                }
                if (q.now - changedAt > 45) {  // (another picture, black or white there, about as often as batches come)
                    changedAt = q.now;
                    want = want ? 0 : 255;
                    page0.px.fill(want);
                    for (let i = 3; i < page0.px.length; i += 4) page0.px[i] = 255;
                    q.decode({...page0, px: page0.px.slice()});
                    q.tiles.push(tileOf(0, 0, SW, SH)); q.tiles.push(batch(0, 1));
                    for (let i = 0; i < 6; i++) await turn();
                }
                if (q.now < (q.next || 0)) return;
                q.next = q.now - q.now % 16 + 16;
                q.present();
                q.frame();
                await turn();
                // (a picture is old once the canvases have shown another: each is there for 45 ms)
                const now = q.on ? q.shown.dot : {x: place(dots), level: level(view)};
                seen.updates++;
                if (q.on) seen.up++;
                if (now.x < screen.x - 1e-6) seen.back++;
                if (now.level !== screen.level && screen.under === screen.level && now.level !== level(view)) seen.old++;
                screen = {...now, under: level(view)};
            });
        }
        ok('pen video: whatever its first frame, or a later one, takes, and up to 12 ms from sent to shown, the pen never goes back (' + seen.back + '), nor the picture (' +
            seen.old + '), at ' + seen.updates + ' updates, ' + seen.up + ' with it on',
            seen.back === 0 && seen.old === 0 && seen.up > seen.updates * 0.6 && seen.up < seen.updates);
    }
    // Nor does it come up with a frame of long ago, while the canvases are brought up to date in that paint: here
    // its first frame after Transparent paper took 100 ms.
    {
        const q = await writing(SAFARI);
        await q.up();
        q.button('clear').click();
        await q.up();
        const c = q.pen.srcObject.canvas.ctx, put = c.putImageData, n = q.sent.length;
        c.putImageData = (...a) => { c.putImageData = put; q.advance(100); return put(...a); };
        q.button('clear').click(); await turn();
        const one = q.sent.length === n + 1;
        q.fast.push(packet([q.at(100, 60, {state: 1})])); await turn();
        q.present();
        const old = q.on;
        q.frame();
        await q.up();
        ok('pen video: a frame of 100 ms ago does not bring it up while the pen moves on, one drawn since does', one && !old && q.on);
    }
    // A browser that presents its frames too late to show: tried for about a second of the pen moving, then
    // let go until the pen comes next; and one that is quick enough shows it all the while.
    {
        const tried = async lag => {
            const q = await writing(SAFARI, {lag});
            let up = 0, n = 0;
            await q.go(3000, async now => { if (now % 4 === 0) { q.fast.push(packet([q.at(60 + n++ % 90, 60, {state: 1})])); await turn(); } if (q.on) up++; });
            const at = q.sent.length ? q.sent[q.sent.length - 1].at - 1040 : 0, gone = !q.pen;
            await q.off(); await q.go(30); await q.up();
            return {up: up / 3000, at, gone, again: !!q.pen};
        };
        const quick = await tried(12), late = await tried(24);
        ok('pen video: frames presented 12 ms after they are sent show it (' + (100 * quick.up).toFixed(0) + '% of 3 s), 24 ms after never do, and it is let go after ' + late.at +
            ' ms, until the pen comes next', quick.up > 0.95 && !quick.gone && late.up === 0 && late.gone && late.at > 900 && late.at < 1200 && late.again);
    }
    // Where frames are presented late the video comes up as the pen holds still, when all the canvases have is in it:
    // that the playout's clock goes on then (Playout.waiting) is nothing to be drawn.
    {
        const q = await writing(SAFARI, {lag: 24});
        let up = 0, x = 60;
        await q.go(200, async now => { if (now % 8 === 3) { q.fast.push(packet([q.at(x++, 60, {state: 1})])); await turn(); } if (q.on) up++; });
        const moving = up, from = q.now;
        let after = 0;
        await q.go(200, async now => { if (now % 8 === 3) { q.fast.push(packet([q.at(x, 60, {state: 1})])); await turn(); } if (q.on && !after) after = q.now - from; });
        ok('pen video: with frames presented 24 ms late it is not shown while the pen moves (' + moving + ' ms), and is ' + after + ' ms after it stops over one place', moving === 0 && after > 0 && after < 120);
    }
    // The pace: samples every ms, no animation frame at all. Then the pen holds still, and leaves.
    {
        const q = await writing(SAFARI);
        q.sent.length = q.raf.length = 0;
        let x = 40;
        await q.run(100, async () => { q.fast.push(packet([q.at(++x, 60)])); await turn(); });
        const gaps = q.sent.slice(1).map((f, i) => f.at - q.sent[i].at);
        ok('pen video: at most once in 4 ms, however often samples come (' + q.sent.length + ' frames in 100 ms, ' + Math.min(...gaps) + ' to ' + Math.max(...gaps) + ' ms apart)',
            Math.min(...gaps) === 4 && Math.max(...gaps) === 4);
        await q.run(140);
        const out = q.pen.srcObject.canvas, last = out.ctx.calls.filter(c => c[0] === 'arc').pop();
        ok('pen video: what is still to play is drawn by the timer alone, to the last sample, and then nothing', Math.abs(last[1] - 140.5 * 0.75) < 1e-6 &&
            q.sent[q.sent.length - 1].at < q.now - 20);
        const made = () => q.canvases.filter(c => c.width === 180 && c.height === 240).length, had = made();
        q.fast.push(packet([q.at(50, 100, {down: true}), q.at(60, 100), q.at(70, 100)])); await turn(); await q.run(30);
        const pen = made();
        q.fast.push(styleOf(4, 0.4, SW, SH)); q.fast.push(packet([q.at(80, 100, {down: true}), q.at(90, 100), q.at(100, 100)])); await turn(); await q.run(30);
        const seen = made();
        for (let i = 0; i < 20; i++) { q.fast.push(packet([q.at(101 + i, 100)])); await turn(); await q.run(4); }
        ok('pen video: a second canvas only once a see-through tool draws, and no other for its frames', pen === had && seen === had + 1 && made() === seen);
        const n = q.sent.length;
        for (let i = 0; i < 6; i++) { q.fast.push(packet([q.at(140, 60, {state: 1})])); await turn(); await q.run(5); }
        const lifted = q.sent.length;
        for (let i = 0; i < 6; i++) { q.fast.push(packet([q.at(140, 60, {state: 1})])); await turn(); await q.run(5); }
        ok('pen video: a pen held still sends no frame again', lifted > n && q.sent.length === lifted);
    }
    // The same with frames that cost 1 ms each: every one is asked for by the timer of the one before, and the
    // browser gives such a chain of timers no less than 4 ms each (page(): nest), which on top of the cost
    // would be a frame every 5 ms or more.
    {
        const gaps = async chain => {
            const q = await writing(SAFARI, {chain, storage: {'grimoire.live.ahead': '0'}});
            await q.up();  // (the playout goes on by the draws that are seen: the video's, no canvas' in between)
            const c = q.pen.srcObject.canvas.ctx, put = c.putImageData;
            c.putImageData = (...a) => { q.advance(1); return put(...a); };
            q.sent.length = q.raf.length = 0;
            let next = q.now + 1, list = [];
            await q.run(400, async now => {
                if (now % 16 === 0) q.present();
                for (; next <= now; next++) if (next % 4 === 0) list.push(Object.assign(q.at(40 + (next >> 2) % 150, 60, {state: 1}), {t: next + q.t}));
                if (list.length >= 5) { q.fast.push(packet(list.splice(0))); await turn(); }
            });
            const g = q.sent.slice(1).map((f, i) => f.at - q.sent[i].at).slice(20);
            return [Math.min(...g), g.reduce((a, b) => a + b, 0) / g.length, Math.max(...g), g.filter(v => v === 4).length / g.length];
        };
        const now = await gaps(false), without = await gaps(true);
        // (but where the hold is a little short for a burst: nothing new is no frame)
        ok('pen video: frames of 1 ms, samples in bursts of 20, come every 4 ms too (' + now.slice(0, 3).map(v => v.toFixed(1)).join(' / ') + ' ms, least, mean and most, ' +
            (100 * now[3]).toFixed(0) + '% of them 4; ' + without.slice(0, 3).map(v => v.toFixed(1)).join(' / ') + ' with the timers a chain)', now[0] === 4 && now[2] <= 8 && now[3] > 0.9 && without[1] > 4.5);
    }
    // A frame that takes long (a stall, a page turn) leaves the page as long again, 16 ms at most.
    {
        const slow = [];
        const q = await writing(SAFARI);
        await q.up();
        const after = async ms => {
            await q.run(20, () => { q.present(); });
            const c = q.pen.srcObject.canvas.ctx, put = c.putImageData;
            c.putImageData = (...a) => { c.putImageData = put; q.advance(ms); return put(...a); };
            const was = q.sent.length;
            q.fast.push(packet([q.at(100 + ms % 9, 60, {state: 1})])); await turn();
            for (let i = 0; i < 4 && q.sent.length === was; i++) await q.run(1);  // (4 ms after the clock's last draw)
            const n = q.sent.length, t = q.sent[n - 1].at - ms;
            q.raf.length = 0;
            let x = 0;
            await q.run(40, async () => { q.fast.push(packet([q.at(60 + x++, 60, {state: 1})])); await turn(); });
            slow.push(q.sent[n].at - t);
        };
        // (the first play(), 118 ms, is no part of the frame it follows)
        const cold = await writing(SAFARI, {video: {play() { if (this.className === 'penvideo') { cold.advance(118); played = cold.now; } return Promise.resolve(); }}});
        let cx = 60, played = 0;
        await cold.run(30, async () => { cold.fast.push(packet([cold.at(cx++, 60, {state: 1})])); await turn(); });
        const again = cold.sent.find(f => f.at > played).at - played;
        await after(0); await after(6); await after(300);
        ok('pen video: a slow frame leaves the page as long again, 16 ms at most: the next after ' + slow.join(', ') + ' ms for frames of 0, 6 and 300; after a first play() of 118 ms, ' + again,
            again <= 4 && slow[0] === 4 && slow[1] === 12 && slow[2] >= 316 && slow[2] <= 320);
    }
    // The playout paces it: samples in bursts of 16 ms, the dot of each frame where the playout had got to
    // then, and on from the one before in even steps, no burst drawn as it came.
    {
        const seen = [];
        const q = await writing(SAFARI, {source: SOURCE.replace('playout = new Playout();', 'playout = window.playout = new Playout();'), window: {seen}});
        const ink = new FastInk(), style = readStyle(styleOf(0, 1, SW, SH).subarray(5)), po = q.window.playout;
        const take = b => { for (const s of readSamples(b.subarray(5)).samples) { ink.heard(q.now, s.ms); ink.accept(s, style); } q.fast.push(b); };
        let x = 20, burst = [], done = 0, off = 0, last = null, from = 0;
        const steps = [], calls = () => q.pen.srcObject.canvas.ctx.calls.filter(c => c[0] === 'arc').filter((c, i) => i % 3 === 2);  // (the dot's fill)
        await q.go(600, async now => {
            if (q.on && !from) { from = now; q.sent.length = 0; q.pen.srcObject.canvas.ctx.calls.length = 0; }
            const arcs = q.on ? calls() : [];
            for (; q.on && done < q.sent.length; done++) {
                const at = arcs[done][1] / 0.75 - 0.5;
                if (done === q.sent.length - 1 && q.sent[done].at === po.shownAt) off = Math.max(off, Math.abs(at - (ink.guess(po.shown, q.sent[done].at) || ink.penAt(po.shown)).x));
                if (now - from > 200) steps.push((at - last.x) / (q.sent[done].at - last.at));
                last = {x: at, at: q.sent[done].at};
            }
            if (now % 4 === 0) burst.push(q.at(x += 0.25 * 4, 60, {state: 1}));
            if (now % 16) return;
            take(packet(burst));
            burst = [];
            await turn();
        });
        const even = steps.filter(v => v > 0.125 && v < 0.5).length / steps.length;
        ok('pen video: samples in bursts of 16 ms play out: each of ' + done + ' frames has the dot where the playout is (off by ' + off.toFixed(4) +
           ' px at most), and ' + (100 * even).toFixed(0) + '% of ' + steps.length + ' steps are the pen\'s own pace within a half and twice of it', done > 40 && off < 0.01 && even > 0.9);
    }
    // Two places draw (#635), the canvases in animation frames and the video 4 ms apart, and one playout says when
    // each sample shows: its clock is moved on by the one that is seen alone, and what is seen never goes back as
    // the video comes and goes. Then the pen near and still: nothing to send; and its samples stopped (a link that
    // stalls, a stream lost): the clock runs on for 250 ms, and then nothing of the page's is out.
    for (const [name, ua, vendor] of [['Safari', SAFARI], ['Chrome', ...OTHERS.Chrome]]) {
        const asks = [];
        const q = await writing(ua, {vendor, source: SOURCE.replace('playout = new Playout();', `playout = window.playout = new Playout();
            Object.defineProperty(playout, 'clock', {value(now, by) { const r = Playout.prototype.clock.call(playout, now, by); window.asks.push([now, by, r, pvid.shown]); return r; }});`), window: {asks}});
        let x = 40, wait = [], back = 0, last = -Infinity, shown = 0, changes = 0, was = false, wrong = 0;
        const places = {};
        await q.go(2000, async now => {
            if (now % 4 === 0) wait.push(q.at(20 + (x += 0.7) % 150, 60 + x % 50, {state: 1}));
            if (wait.length && (now % 7 === 0 || now % 11 === 3)) { q.fast.push(packet(wait.splice(0))); await turn(); }
            if (now % 300 === 150 && q.pen) q.button('clear').click();
            if (now % 300 === 250 && q.pen) q.button('clear').click();
            if (q.on !== was) { was = q.on; changes++; }
            if (q.on) shown++;
            for (const [, by, t, up] of asks.splice(0).filter(a => a[2] < Infinity)) {  // (Infinity: no sample yet)
                if (by !== null && t < last) back++;
                if (up ? by === 'page' : by === 'video') wrong++;
                places[by] = (places[by] || 0) + 1;
                last = Math.max(last, t);
            }
        });
        if (name === 'Safari') {
            ok('two clocks: over ' + changes + ' comings and goings of the video (it showed ' + shown + ' ms of 2000) the time shown never goes back, and is moved on by the place that is seen (' +
                JSON.stringify(places) + ')', changes >= 10 && shown > 700 && shown < 1900 && places.page > 10 && places.video > 100 && places.null > 50 && back === 0 && wrong === 0);
            await q.up();
        } else ok('two clocks: another browser asks for its canvases alone, never back', shown === 0 && back === 0 && wrong === 0);
        for (let i = 0; i < 10; i++) { q.fast.push(packet([q.at(100, 80, {state: 1})])); await turn(); await q.go(4); }
        const sent = q.sent.length;
        asks.length = 0;
        for (let i = 0; i < 100; i++) { q.fast.push(packet([q.at(100, 80, {state: 1})])); await turn(); await q.go(4); }
        const still = asks.length, none = q.sent.length - sent;
        asks.length = 0;
        const from = q.now;
        await q.go(400);
        const after = asks.length, until = asks[after - 1][0] - from;
        ok('two clocks, ' + name + ': a pen held still for 400 ms sends no video frame (' + still + ' times the clock is asked); once its samples stop it is asked ' + after +
            ' times more, for ' + until + ' ms, and then no timer and no animation frame is out', none === 0 && q.sent.length === sent && still <= 130 && until >= 200 && until <= 260 &&
            after <= 84 && q.timers.every(t => t.ran) && q.raf.length === 0);
    }
    // Each reason it hides, at once, and that it comes back only with a frame drawn and presented since.
    {
        const q = await writing(SAFARI, {window: {open: () => null}});
        await q.up();
        ok('pen video: up and showing while the pen hovers', q.on);
        const back = async () => { await q.up(); return q.on; };
        const doc = q.document, vis = q.handlers['document.visibilitychange'];
        const hides = async (name, act, undo) => {
            const was = q.on;
            act();
            await turn();
            const hid = !q.on, n = q.sent.length;
            await q.up();
            const kept = !q.on;
            undo();
            const before = q.on;  // (nothing brings it back but a new frame)
            ok('pen video: ' + name + ' hides it at once, for as long as it lasts, and it comes back after a frame drawn since', was && hid && kept && !before && await back());
        };
        const clear = q.button('clear'), wheel = q.elements.find(e => e.className === 'viewport').listeners.wheel[0];
        await hides('Transparent paper', () => clear.click(), () => clear.click());
        await hides('Monitor mode', () => q.handlers.keydown({key: 'm'}), () => q.handlers.keydown({key: 'm'}));
        await hides('the picture enlarged past the screen\'s pixels', () => q.elements.find(e => e.textContent === '200%').click(), () => q.handlers.keydown({key: '0'}));
        await hides('a hidden tab', () => { doc.hidden = true; vis(); }, () => { doc.hidden = false; vis(); });
        await hides('a password typed on the Kindle (paused)', () => q.tiles.push(frame(5, new Uint8Array([4, 0, 255]))), () => q.tiles.push(frame(5, new Uint8Array([0, 0, 255]))));
        // A zoom: hidden while the gesture lasts, then until a frame of the new size.
        wheel({ctrlKey: true, deltaY: 30, deltaMode: 0, clientX: 50, clientY: 50, preventDefault() {}});
        const during = q.on;
        await q.run(160, async now => { if (now % 16 === 0) q.frame(); if (now % 4 === 0) { q.fast.push(packet([q.at(60 + now % 7, 60, {state: 1})])); await turn(); } });
        const w = q.view.width, out = q.pen.srcObject.canvas;
        q.present({width: 180, height: 240});
        const old = q.on;
        await q.near(2);
        q.present();
        ok('pen video: a zoom hides it, and a frame of the old size does not bring it back, one of the new does (' + w + ' px wide)', !during && w !== 180 &&
            out.width === w && !old && q.on);
        q.handlers.keydown({key: '0'});
        ok('pen video: a size chosen hides it in the same breath, before a frame of it', !q.on);
        await back();
        // The pixel ratio, with a resize event and without.
        const win = q.window;
        win.devicePixelRatio = 1;
        q.fast.push(packet([q.at(61, 61, {state: 1})])); await turn();
        const ratio = q.on;
        await back();
        ok('pen video: another pixel ratio hides it, the page is laid out for it, and it comes back at the new size', !ratio && q.view.width === 90 &&
            q.pen.srcObject.canvas.width === 90 && q.on);
        win.devicePixelRatio = 2; q.handlers.resize(); await turn();
        const sized = q.on;
        await q.up();
        const lasts = q.on;  // (the exact picture comes 150 ms after the last)
        await q.go(150);
        ok('pen video: a resize hides it, until the exact picture of the new size', !sized && !lasts && await back() && q.view.width === 180);
        // Frames sent and none presented.
        const at = q.now;
        q.stuck = true;
        let gone = 0, let_go = 0, n = 0;
        await q.go(2600, async now => {
            if (!gone && !q.on) gone = now - at;
            if (!let_go && !q.pen) let_go = now - at;
            if (now % 4 === 0) { q.fast.push(packet([q.at(60 + n++ % 9, 60, {state: 1})])); await turn(); }
        });
        ok('pen video: frames sent and none presented hide it in about 250 ms (' + gone + '), and let it go after 2 s (' + let_go + ') until the pen comes next',
            gone >= 230 && gone <= 290 && let_go >= 1980 && let_go <= 2600 && !q.pen);  // (from the first frame not presented, up to 16 ms before)
        q.stuck = false;
        await q.up();
        const still = !q.pen;
        await q.off(); await q.go(30);
        ok('pen video: and it is back with the pen\'s next coming', still && await back());
        // The last frames of a pen that leaves, never presented: let go after it has left.
        q.stuck = true;
        await q.near(3); await q.off(); await q.go(2600);
        const left = !q.pen;
        q.stuck = false;
        ok('pen video: let go after the pen has left, it is back with the pen\'s next coming too', left && await back());
        // The track's end.
        const v = q.pen, track = v.srcObject.track;
        track.onended();
        ok('pen video: its track ended, it is taken away', !q.pen && v.removed && v.srcObject === null && !q.on);
        await q.off(); await q.go(30);
        // A pop-out takes the picture.
        await back();
        const body = {className: '', style: {}, classList: {toggle() {}}, append() {}};
        win.open = () => ({document: {head: {append() {}}, body, addEventListener() {}}, closed: false, innerWidth: 100, innerHeight: 100, devicePixelRatio: 1,
            focus() {}, addEventListener() {}, requestAnimationFrame() {}, close() { this.closed = true; }});
        q.button('pip').click();
        await q.up();
        ok('pen video: let go when the picture goes to a window of its own', !q.pen);
    }
    {
        const q = await writing(SAFARI, {refuse: true});
        await q.near(3);
        const tried = q.elements.filter(e => e.className === 'penvideo').length;
        await q.near(5);
        ok('pen video: play() refused, it is taken away and not tried again while the pen stays', !q.pen && tried === 1 &&
            q.elements.filter(e => e.className === 'penvideo').length === 1);
        await q.off(); await q.go(30); await q.near(2);
        ok('pen video: but it is when the pen comes next', q.elements.filter(e => e.className === 'penvideo').length === 2);
    }
    // The pen gone: half a second after it and its last ink, nothing of it runs; a batch then is the
    // animation frame's alone; Live view off lets it go.
    {
        const q = await writing(SAFARI);
        await q.up();
        q.fast.push(packet([q.at(80, 80, {down: true})])); await turn(); await q.go(4);
        q.fast.push(packet([q.at(90, 90)])); await turn(); await q.go(4);
        const ack = q.now + q.t - 4;
        await q.off();
        await q.go(700);
        const waits = q.on;  // (its ink is not in the picture yet)
        q.tiles.push(tileOf(60, 60, 40, 40)); q.tiles.push(batch(ack * 1000, 1, ack));
        for (let i = 0; i < 5; i++) await turn();
        const from = q.now;
        let hid = 0;
        await q.go(700, async now => { if (!hid && !q.on) hid = now - from; });
        const n = q.sent.length, timers = q.timers.length;
        ok('pen video: shown until half a second after the pen has left and its last ink is in the picture (' + hid + ' ms)', waits && hid >= 500 && hid <= 510 && !!q.pen);
        ok('pen video: then no timer and no animation frame is out', q.timers.every(t => t.ran) && q.raf.length === 0);
        q.tiles.push(tileOf(10, 10, 40, 40)); q.tiles.push(batch(0, 1));
        for (let i = 0; i < 5; i++) await turn();
        await q.go(100);
        ok('pen video: the pen away, a batch is drawn in the animation frame alone', q.sent.length === n && q.timers.length === timers);
        await q.up();
        ok('pen video: the pen back, it shows again, the same one', q.on && q.elements.filter(e => e.className === 'penvideo').length === 1);
        const v = q.pen, out = v.srcObject.canvas, track = v.srcObject.track;
        q.fast.push(frame(5, new Uint8Array([3, 0, 255]))); q.tiles.push(frame(5, new Uint8Array([3, 0, 255])));
        for (let i = 0; i < 5; i++) await turn();
        ok('pen video: Live view turned off, it is let go: no element, no capture, no canvas', !q.pen && v.removed && track.stopped && out.width === 0 && out.height === 0);
    }
    // A batch while it shows: in it before any animation frame, with the ink it vouches for gone.
    {
        const q = await writing(SAFARI);
        await q.up();
        q.fast.push(packet([q.at(80, 80, {down: true}), q.at(100, 80), q.at(120, 90)])); await turn(); await q.go(30);
        const out = q.pen.srcObject.canvas, ack = q.now + q.t;
        const inked = out.ctx.calls.slice(-20).some(c => c[0] === 'lineTo');
        await q.run(5);
        out.ctx.calls.length = 0;
        q.raf.length = 0;
        const n = q.sent.length, views = q.view.ctx.calls.length;
        q.tiles.push(tileOf(0, 200, 40, 40)); q.tiles.push(batch(ack * 1000, 1, ack));
        for (let i = 0; i < 5; i++) await turn();
        await q.run(5);
        const puts = out.ctx.calls.filter(c => c[0] === 'putImageData').map(c => c.slice(4));
        ok('pen video: a tile batch is in it as soon as it is read, what it changed alone, its ink retired', q.on && inked && q.sent.length > n && puts.length > 0 &&
            puts.every(r => r[2] * r[3] < 180 * 240 * 0.7) && puts.some(r => r[1] + r[3] >= 170) && !out.ctx.calls.some(c => c[0] === 'lineTo') && q.view.ctx.calls.length > views);
    }
    // Its pixels are the canvases' under it at every animation frame, through the whole script: strokes,
    // the highlighter, white ink, tiles, a look step, a zoom, the dot's size, the toolbar off; at a view in
    // the screen's exact ratio, and at one whose sides are rounded.
    for (const tall of [152, 149]) {
        const q = await writing(SAFARI, {pixels: 'drawn', tall});
        let worstOff = 0, compared = 0;
        const [view, penLayer, inkLayer] = [q.canvases[3], q.canvases[4], q.canvases[5]], size = view.width + ' x ' + view.height;
        await script(q, async () => {
            if (!q.on) return;
            q.advance(5);  // (a time both may draw at: the same place in the playout)
            q.frame();
            await turn();
            if (!q.on || q.of(q.pen.srcObject.canvas).pop().at !== q.now) return;
            compared++;
            worstOff = Math.max(worstOff, worstDrawn(q.pen.srcObject.canvas.ctx.raster(), stacked([view, inkLayer, penLayer])));
        });
        ok('pen video: the same pixels as the picture, the quick ink and the dot under it, within ' + worstOff.toFixed(3) + ' of 255 at each of ' + compared +
            ' animation frames, from a view of ' + size, compared > 25 && worstOff <= 1.01);
    }
    // What a batch takes away goes from it whole, down to the last row: a band low on the page, then the page.
    {
        const q = await writing(SAFARI, {pixels: 'drawn', tall: 149});
        const under = [q.canvases[3], q.canvases[5], q.canvases[4]], off = [], ruled = new Uint8ClampedArray(SW * SH * 4).fill(255);
        for (let i = 0; i < ruled.length; i += 4) if (i / 4 % SW % 8 < 4) ruled[i] = ruled[i + 1] = ruled[i + 2] = 0;
        const tile = async (y, h, px) => {
            q.decode({px, width: SW, height: h, close() {}});
            q.tiles.push(tileOf(0, y, SW, h)); q.tiles.push(batch(0, 1));
            for (let i = 0; i < 6; i++) await turn();
            await q.up(); await q.go(48);
            if (q.on) off.push(worstDrawn(q.pen.srcObject.canvas.ctx.raster(), stacked(under)));
        };
        await q.up();
        await tile(0, SH, ruled);
        for (let y = 200; y < 300; y += 20) await tile(y, 20, new Uint8ClampedArray(SW * 20 * 4).fill(255));
        await tile(0, SH, new Uint8ClampedArray(SW * SH * 4).fill(255));
        ok('pen video: ink taken away low on the page, and a page turned, leave no row of the old in it, at 174 x 234 (off by ' + Math.max(...off).toFixed(2) + ' of 255)',
            under[0].width === 174 && under[0].height === 234 && off.length === 7 && Math.max(...off) <= 1.01);
    }
    // One dot at most: where the canvases keep their pixels at a layout (a chosen size on a display of another
    // pixel ratio; one enlarged by the browser), the last dot is not left on them.
    {
        const dots = c => c.ctx.raster().filter((v, i) => i % 4 === 3 && v > 0).length, left = [], sized = [];
        for (const [from, act] of [['50%', q => { q.window.devicePixelRatio = 1; }], ['150%', q => q.button('200%').click()]]) {
            const q = await writing(SAFARI, {pixels: 'drawn'});
            const hover = (x, ms) => q.go(ms, async now => { if (now % 4 === 0) { q.fast.push(packet([q.at(x, 100, {state: 1})])); await turn(); } });
            q.button(from).click(); await q.go(200);
            await hover(60, 80);
            const had = dots(q.canvases[4]), was = q.canvases[4].sized;
            act(q); await turn(); await hover(180, 100);
            await q.off(); await q.go(800);
            sized.push(had > 0 && q.canvases[4].sized === was);
            left.push(dots(q.canvases[4]));
        }
        ok('pen video: another pixel ratio at a chosen size, and 150% to 200%, leave no dot behind once the pen has gone (' + left.join(' and ') + ' pixels)',
            sized.every(Boolean) && left.every(n => n === 0));
    }
    // The canvases under it go on in animation frames as without it, and a recording is the same.
    {
        class Recorder {
            static isTypeSupported(t) { return /^video\/mp4/.test(t); }
            start() {}
            stop() {}
        }
        const run = async source => {
            const q = await writing(SAFARI, {source, pixels: 'drawn', globals: {MediaRecorder: Recorder}, window: {MediaRecorder: Recorder}});
            q.elements.find(e => e.className === 'ic ic-rec').click();
            const seen = [[], []];
            let covered = 0;
            const pixels = c => Array.from(c.ctx.raster()).reduce((a, v) => (a * 31 + Math.round(v * 8)) % 1e9, 7);
            await script(q, () => { if (q.on) covered++; seen[0].push(pixels(q.view)); seen[1].push(pixels(q.canvases[6])); });
            const words = c => c.ctx.calls.map(k => k.map(v => typeof v === 'object' ? 'pixels' : typeof v === 'number' ? v.toFixed(3) : v).join(' '));
            return {ink: words(q.canvases[5]), dot: words(q.canvases[4]), view: seen[0], film: seen[1], covered};
        };
        // (the playout goes on by the draws that are seen, so with it the canvases have the pen where the video does)
        const on = await run(plainPlayout(SOURCE)), off = await run(plainPlayout(SWITCHED_OFF));
        ok('pen video: the quick ink\'s and the dot\'s canvases are drawn as without it, call for call (' + on.ink.length + ' and ' + on.dot.length + ')' +
            firstOff(on.ink, off.ink) + firstOff(on.dot, off.dot), on.covered > 25 && off.covered === 0 && on.ink.length > 500 && !firstOff(on.ink, off.ink) && !firstOff(on.dot, off.dot));
        ok('pen video: and the picture and a recording have the same pixels at every animation frame (' + on.film.length + ', the video over ' + on.covered + ' of them)' +
            firstOff(on.view, off.view) + firstOff(on.film, off.film), !firstOff(on.view, off.view) && !firstOff(on.film, off.film) && new Set(on.film).size > 20);
    }
    // The latency readout: each sample's age once, where it shows first.
    {
        const aged = [];
        const count = src => src.replace('ages.add(ages.samples, now, s.ms);', 'window.aged.push([now, s.ms]);');
        const q = await writing(SAFARI, {source: count(SOURCE), window: {aged}, respond: url => url === '/live/time' ? {ok: true, json: async () => ({ms: 6000})} : null});
        q.elements.find(e => e.textContent === 'latency').click(); await turn();
        const given = [], on = new Set(), meter = q.elements.find(e => e.tag === 'output');
        let marked = 0, wrong = 0;
        await q.go(400, async now => {
            if (now % 5 === 0) { const p = q.at(40 + now % 100, 60, {state: 1}); given.push(p.t); q.fast.push(packet([p])); await turn(); }
            if (now === 1300 || now === 1340) q.button('clear').click();
            if (q.on) on.add(now);
        }, () => { if (meter.textContent.includes('\u25b6') !== q.on) wrong++; else if (q.on) marked++; });
        await q.go(60);
        const covered = aged.filter(a => on.has(a[0]));  // (it covered the page then: each at one of its own frames, never at an animation frame between)
        ok('latency: ' + given.length + ' samples, each counted once, by the video while it covers the page (' + covered.length + ' of them) and by the canvases while not',
            aged.map(a => a[1]).join() === given.join() && covered.length > 40 && covered.length < given.length && covered.every(a => q.sent.some(f => f.at === a[0])));
        ok('latency: a play sign after the pen\'s age while the video covers the page, and only then (' + marked + ' frames)', wrong === 0 && marked > 10 && marked < 25);
    }
    // A batch that takes 10 ms to draw comes with the pen as far as it is after that, its age counted then.
    {
        const aged = [], from = [];
        const count = src => src.replace('ages.add(ages.samples, now, s.ms);', 'window.aged.push([now, s.ms]);');
        const q = await writing(SAFARI, {source: count(SOURCE), window: {aged}, respond: url => url === '/live/time' ? {ok: true, json: async () => ({ms: 6000})} : null});
        q.elements.find(e => e.textContent === 'latency').click(); await turn();
        const raw = q.canvases[1].ctx, read = raw.getImageData;
        await q.up();
        let x = 40, slow = false;
        raw.getImageData = (...a) => { if (slow) { q.advance(10); slow = false; from.push(q.now); } return read(...a); };
        await q.go(400, async now => {
            if (now % 4 === 0) { q.fast.push(packet([q.at(40 + x++ % 150, 60, {state: 1})])); await turn(); }
            if (now % 40 === 5 && q.on) { slow = true; q.tiles.push(tileOf(10, 200, 40, 40)); q.tiles.push(batch(0, 1)); for (let i = 0; i < 6; i++) await turn(); }
        });
        const at = from.filter(t => q.sent.some(f => f.at === t)), then = at.filter(t => aged.some(a => a[0] === t));
        ok('pen video: with a batch that takes 10 ms, its frame has the pen and its ages as they are after it (' + then.length + ' of ' + at.length + ' such frames; none from before: ' +
            aged.filter(a => from.includes(a[0] + 10)).length + ')', at.length >= 6 && then.length === at.length && !aged.some(a => from.includes(a[0] + 10)));
    }
    // A pen held still over ink not yet in the picture: a change of the dot, of its switch and of the
    // toolbar's (which the ink keeps off while it shows) is a frame of its own, with the canvases' pixels.
    {
        const q = await writing(SAFARI, {pixels: 'drawn'});
        await q.up();
        q.fast.push(packet([q.at(10, 40, {down: true}), q.at(40, 80), q.at(70, 90)])); await turn();
        await q.go(80, async now => { if (now % 4 === 0) { q.fast.push(packet([q.at(70, 90, {state: 1})])); await turn(); } });
        const select = q.elements.find(e => e.tag === 'select'), text = t => q.elements.find(e => e.textContent === t);
        const off = [];
        for (const [name, act] of [['its size', () => { select.value = 'large'; select.change(); }], ['its color', () => q.elements.filter(e => e.className === 'swatch')[1].click()],
            ['its switch', () => text('pen').click()], ['and back', () => text('pen').click()], ['the toolbar\'s switch', () => text('toolbar').click()]]) {
            await q.run(10);
            const n = q.sent.length;
            act();
            await q.run(4);  // (the pen near, its sample just now: the playout's clock still runs, and the quick clock with it)
            q.frame();
            await turn();
            const d = worstDrawn(q.pen.srcObject.canvas.ctx.raster(), stacked([q.canvases[3], q.canvases[5], q.canvases[4]]));
            if (q.sent.length !== n + 1 || d > 1.01 || !q.on) off.push(name + ' ' + d);
        }
        ok('pen video: over a pen held still, the dot\'s size, color and switch and the toolbar\'s switch are one frame each, the canvases\' pixels' + (off.length ? ' (' + off + ')' : ''), off.length === 0);
    }
    // Video PiP while the tab shows: drawn as the samples come, in the playout's time, at most once in
    // 4 ms; the pen's video is let go meanwhile. With the tab hidden, as in any other browser.
    {
        const win = {width: 60, height: 80, addEventListener() {}};
        const q = await writing(SAFARI, {pip: win, video: {readyState: 1, videoWidth: 640, videoHeight: 852}});
        await q.up();
        const had = !!q.pen;
        const video = q.elements.find(e => e.className === 'pipvideo'), out = video.srcObject.canvas;
        Object.assign(video, {videoWidth: out.width, videoHeight: out.height});
        q.button('pictureInPicture').click(); await turn(); await q.go(40);
        ok('pip (Safari): it floats, and the pen\'s video is let go', had && !q.pen && q.button('pictureInPicture')['@aria-pressed'] === 'true');
        q.raf.length = 0;
        q.sent.length = 0;
        let x = 40, burst = [];
        await q.run(100, async now => { burst.push(q.at(++x, 60, {state: 1})); if (now % 5 === 0) { q.fast.push(packet(burst.splice(0))); await turn(); } });
        const gaps = q.sent.slice(1).map((f, i) => f.at - q.sent[i].at), arcs = out.ctx.calls.filter(c => c[0] === 'arc');
        ok('pip (Safari): with the tab shown its frames come with the samples, at least 4 ms apart, with no animation frame (' + q.sent.length + ' in 100 ms)',
            q.sent.length >= 20 && Math.min(...gaps) >= 4 && q.sent.every(f => f.canvas === out) && arcs[arcs.length - 1][1] > 100 * out.width / SW);
        const still = async ms => q.run(ms, async now => { if (now % 4 === 0) { q.fast.push(packet([q.at(140, 60, {state: 1})])); await turn(); } });
        await still(60);
        const n = q.sent.length, calls = out.ctx.calls.length;
        await still(400);
        const same = q.sent.length === n && out.ctx.calls.length === calls;
        // (what it showed last while the tab was hidden counts: here a larger dot)
        const select = q.elements.find(e => e.tag === 'select'), medium = select.value;
        const dot = async size => { select.value = size; select.change(); await turn(); await q.run(20); };
        q.document.hidden = true;
        await dot('large');
        const large = q.sent.length;
        q.document.hidden = false;
        await dot(medium);
        ok('pip (Safari): with the tab shown a pen held still sends no frame again, but one with a larger dot while the tab was hidden, and one with the dot as it was', same && large > n &&
            q.sent.length > large);
        await q.off(); await q.run(200);
        q.sent.length = q.raf.length = 0;
        q.tiles.push(tileOf(10, 10, 40, 40)); q.tiles.push(batch(0, 1));
        for (let i = 0; i < 5; i++) await turn();
        ok('pip (Safari): the pen away, a tile batch is a frame as it is read too, and then nothing', q.sent.length === 1 && (await q.run(100), q.sent.length === 1));
        video.leavepictureinpicture(); await q.go(200);
        ok('pip (Safari): brought back with the pen away, no pen video is made', !q.pen && q.button('pictureInPicture')['@aria-pressed'] === 'false');
        const frames = async (ua, source) => {
            const q = await writing(ua, {pip: win, source, video: {readyState: 1}});
            const v = q.elements.find(e => e.className === 'pipvideo');
            Object.assign(v, {videoWidth: v.srcObject.canvas.width, videoHeight: v.srcObject.canvas.height});
            q.button('pictureInPicture').click(); await turn(); await q.go(40);
            q.document.hidden = true;
            q.sent.length = v.srcObject.canvas.ctx.calls.length = 0;
            await q.run(200, async now => { if (now % 5 === 0) { q.fast.push(packet([q.at(40 + now % 100, 60)])); await turn(); } });
            return q.sent.map(f => f.at).join() + v.srcObject.canvas.ctx.calls.map(c => c.map(a => typeof a === 'object' ? '' : a).join(' ')).join();
        };
        const safari = await frames(SAFARI), was = await frames(SAFARI, SWITCHED_OFF);
        ok('pip (Safari): with the tab hidden its frames are what they were, call for call', safari.length > 1000 && safari === was);
    }
    // The PiP window's shape: the video has the picture's from the start, in its exact ratio, and is
    // asked to float only once it knows it; a turned screen turns it.
    {
        const win = {width: 61, height: 81, listeners: {}, addEventListener(t, fn) { this.listeners[t] = fn; }};
        const q = await writing(SAFARI, {pip: win});
        const v = q.elements.find(e => e.className === 'pipvideo'), out = v.srcObject.canvas, pip = q.button('pictureInPicture');
        const shape = () => v['@width'] === String(out.width) && v['@height'] === String(out.height) && v.style.aspectRatio === out.width + ' / ' + out.height;
        ok('pip shape: the video has the picture\'s shape from the first hello (' + out.width + ' x ' + out.height + ')', shape() && out.width * SH === out.height * SW && v.classList.contains('shaped'));
        const n = q.sent.length;
        pip.click(); await turn();
        const asked = q.floated.length, nudged = q.sent.length;
        v.listeners.loadedmetadata[0]({}); await turn();
        const blind = q.floated.length;
        Object.assign(v, {readyState: 1, videoWidth: out.width, videoHeight: out.height});
        v.listeners.loadedmetadata[0]({}); await turn();
        ok('pip shape: a press before the video knows its size sends a frame and waits, and floats it when it does', asked === 0 && blind === 0 && nudged === n + 1 &&
            q.floated.length === 1 && pip['@aria-pressed'] === 'true');
        ok('pip shape: once the window is known, 61 x 81 at two pixels each, its own width and the height that goes with it (' + out.width + ' x ' + out.height + ')',
            shape() && out.width === 122 && out.height === 163);
        q.tiles.push(helloOf(SH, SW)); await turn(); await q.go(20);
        ok('pip shape: the screen turned, the video turns with it (' + out.width + ' x ' + out.height + ')', shape() && out.width * SW === out.height * SH && out.width > out.height);
        v.leavepictureinpicture(); await q.go(20);
        Object.assign(v, {videoWidth: out.width, videoHeight: out.height});
        const m = q.sent.length;
        q.tiles.push(helloOf(SW, SH)); await turn();
        ok('pip shape: turned while it does not float, a frame of the new shape is sent, so the next press floats it so', q.of(out).length > 0 && q.sent.length === m + 1 && shape());
        // No size ever: the line after a second, the next tier at the next press.
        const q2 = await writing(SAFARI, {pip: win, window: {open() { q2.opened = true; return null; }}});
        const note = q2.elements.find(e => e.className === 'note');
        q2.button('pictureInPicture').click(); await q2.run(1010);
        const said = note.textContent;
        q2.button('pictureInPicture').click(); await turn();
        ok('pip shape: a video that never knows its size: "press again" after a second, and the next press goes on to the next way', said === 'pipAgain' && q2.floated.length === 0 && q2.opened === true);
        // One late press, one that floats, the screen turned: a press then waits for the shape as the first did.
        let opened = 0;
        const q3 = await writing(SAFARI, {pip: win, window: {open() { opened++; return null; }}});
        const v3 = q3.elements.find(e => e.className === 'pipvideo'), o3 = v3.srcObject.canvas, press = () => q3.button('pictureInPicture').click();
        const know = () => Object.assign(v3, {readyState: 1, videoWidth: o3.width, videoHeight: o3.height});
        press(); await q3.run(1010);
        know(); press(); await turn();
        const floats = q3.floated.length;
        v3.leavepictureinpicture(); await q3.go(30);
        q3.tiles.push(helloOf(SH, SW)); await turn(); await q3.go(20);
        press(); await turn();
        const waits = opened === 0 && q3.floated.length === 1;
        know(); v3.listeners.loadedmetadata.slice(-1)[0]({}); await turn();
        ok('pip shape: after a late press and one that floats it, a press while the turned shape is not known waits for it again', floats === 1 && waits && q3.floated.length === 2 && opened === 0);
    }
    await guessChecks(ok);
    await drawnChecks(ok);
    await agesChecks(ok);
    // Every other browser: the script's calls are those of a page with none of this in it (the switch
    // off in the source), to the pixel and the byte; and, with LIVE_BASE naming a file, those of that
    // live.js but for the playout (docs/TESTING.md).
    for (const [name, [ua, vendor]] of Object.entries(OTHERS)) {
        const now = await transcript(undefined, ua, vendor), none = await transcript(SWITCHED_OFF, ua, vendor);
        ok('other browsers, ' + name + ': the page is the one without the pen\'s video, call for call (' + now.length + ' calls, timers, frames and sizes)' + firstOff(now, none),
            now.length > 3000 && firstOff(now, none) === '');
        if (process.env.LIVE_BASE) {
            const drawn = lines => lines.filter(l => !/^elements /.test(l));  // (a control more on the page is no draw)
            const base = await transcript(plainPlayout(fs.readFileSync(process.env.LIVE_BASE, 'utf8')), ua, vendor), plain = await transcript(plainPlayout(SOURCE), ua, vendor);
            ok('other browsers, ' + name + ': and ' + process.env.LIVE_BASE + '\'s, the playout of both set aside (' + base.length + ')' + firstOff(drawn(plain), drawn(base)), firstOff(drawn(plain), drawn(base)) === '');
        }
    }
    const safari = await transcript(undefined, SAFARI), none = await transcript(SWITCHED_OFF, SAFARI);
    ok('other browsers: the same script in Safari is not, so it would show', firstOff(safari, none) !== '');
}

// The picture drawn by the browser (#641): Safari's parts for it, for writing(). A tile's PNG here is a real header and
// the levels as they are (pngOf). Its picture comes as WebKit's does: named by a palette as they are, as gray with
// green and blue a little off. The Worker runs the page's own text for it. o.worker: 'works', or 'none' (there is
// none), 'throws' (making one), 'fails' (an error of its own), 'deaf' (no answer), 'refuses' (each picture).
// parts.seen: the pictures decoded by the page and by the Worker, those by a palette, those let go of; the reads of a
// pixel out of getImageData's bytes (a move of them all is none). seen.hold: the Worker's answers wait unread, in
// seen.late, as while the page is held up. o.noise: pixels are read with noise, as with Safari's protection against
// fingerprinting (3 levels of color at most, 3 of opacity; what is drawn has none). o.sharp, o.rough, o.most:
// raster()'s; o.globals: added to the page's.
function drawnParts(o = {}) {
    const seen = {page: 0, worker: 0, palette: 0, made: 0, closed: 0, pixels: 0, workers: 0, stopped: 0, hold: false, late: []};
    const bitmap = where => async blob => {
        const b = blob.bytes, d = new DataView(b.buffer);
        seen[where]++;
        seen.made++;
        const close = () => { seen.closed++; };
        if (b.length < 45) return {px: screenOf(SW, SH), width: SW, height: SH, close};  // (writing()'s first)
        const w = d.getUint32(16), h = d.getUint32(20), named = b[25] === 3, from = b.subarray(named ? 33 + 780 : 33), px = new Uint8ClampedArray(w * h * 4);
        if (named) seen.palette++;
        for (let i = 0; i < w * h; i++) px.set(named ? [from[i], from[i], from[i], 255] : [from[i], from[i] - 1, from[i] - 2, 255], i * 4);
        return {px, width: w, height: h, close};
    };
    const Blob = class { constructor(list) { this.bytes = Buffer.concat(list.map(p => typeof p === 'string' ? Buffer.from(p) : Buffer.from(p.buffer, p.byteOffset, p.byteLength))); this.bytes = Uint8Array.from(this.bytes); } };
    const OffscreenCanvas = class {
        constructor(w, h) { Object.assign(this, {width: w, height: h, ctx: {calls: []}}); }
        getContext(kind, opts) { raster(this, this.ctx, opts); return this.ctx; }
        transferToImageBitmap() { seen.made++; return {ctx: this.ctx, width: this.width, height: this.height, close() { seen.closed++; }}; }
    };
    const Worker = class {
        constructor(url) {
            seen.workers++;
            if (o.worker === 'throws') throw new Error('refused');
            this.scope = {Blob, OffscreenCanvas, createImageBitmap: o.worker === 'refuses' ? async () => { throw new Error('no'); } : bitmap('worker'),
                postMessage: data => { const say = () => { if (seen.hold) seen.late.push(say); else if (!this.over) this.onmessage({data}); }; setImmediate(say); }};
            vm.runInNewContext(Buffer.from(url.bytes).toString(), this.scope);
        }
        postMessage(data) { setImmediate(() => { if (o.worker === 'fails') this.onerror({}); else if (o.worker !== 'deaf' && !this.over) this.scope.onmessage({data}); }); }
        terminate() { this.over = true; seen.stopped++; }
    };
    const noisy = data => data.map((v, i) => v + (i % 4 < 3 ? (i >> 2) * 5 % 7 - 3 : -((i >> 2) % 4)));
    const watch = o.noise ? noisy : data => new Proxy(data, {get(t, k) {
        if (k === 'whole') return t;
        if (typeof k === 'string' && /^\d+$/.test(k)) seen.pixels++;
        const v = t[k];
        return typeof v === 'function' ? v.bind(t) : v;
    }});
    const globals = Object.assign({Blob, URL: {createObjectURL: b => b}}, o.globals);
    if (o.worker !== 'none') globals.Worker = Worker;
    return {seen, opts: {pixels: 'drawn', bitmap: bitmap('page'), globals, drawnAs: {watch, sharp: o.sharp, rough: o.rough, most: o.most}}};
}
const CRC = Int32Array.from({length: 256}, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n; });
const crcOf = b => { let c = -1; for (const v of b) c = CRC[(c ^ v) & 255] ^ (c >>> 8); return ~c >>> 0; };
function pngOf(w, h, levels) {
    const b = new Uint8Array(33 + w * h), d = new DataView(b.buffer);
    b.set([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82]);
    d.setUint32(16, w); d.setUint32(20, h); b[24] = 8;
    d.setUint32(29, crcOf(b.subarray(12, 29)));
    b.set(levels, 33);
    return b;
}
// The page with those parts, a model of the Kindle's screen beside it: q.draw(x, y, w, h, level) sends a tile of
// level(x, y) and its batch; q.want(look): the picture as the loops make it, at the view's size.
const DRAWN = SOURCE.replace("let byBrowser = penVideo && drawsAlike();", 'let byBrowser = penVideo && drawsAlike(); window.now = () => ({byBrowser, look: tableLook}); window.loops = () => { byBrowser = false; };');
if (DRAWN === SOURCE) throw new Error('live_browser_check: byBrowser not found');
async function drawnPage(o = {}, more = {}) {
    const parts = drawnParts(o), q = await writing(SAFARI, Object.assign({source: DRAWN, tall: o.tall, wide: o.wide}, parts.opts, more));
    q.seen = parts.seen;
    q.screen = screenOf(SW, SH);
    q.settle = async (ms = 24) => { for (let i = 0; i < 12; i++) await turn(); await q.go(ms); };
    q.send = async (x, y, w, h, level, ...b) => {
        const levels = new Uint8Array(w * h), at = new Uint8Array(8), d = new DataView(at.buffer);
        for (let r = 0; r < h; r++) for (let c = 0; c < w; c++) {
            const v = levels[r * w + c] = level(x + c, y + r), i = ((y + r) * SW + x + c) * 4;
            q.screen[i] = q.screen[i + 1] = q.screen[i + 2] = v;
        }
        [x, y, w, h].forEach((v, i) => d.setUint16(i * 2, v, true));
        q.tiles.push(frame(2, Buffer.concat([at, pngOf(w, h, levels)])));
        q.tiles.push(batch(...(b.length ? b : [0, 1])));
    };
    q.draw = async (...a) => { await q.send(...a); await q.settle(); };
    // [the largest difference of a channel at any pixel, the mean], over white and over black where it is clear.
    q.off = (canvas = q.view) => {
        const look = q.window.now().look, want = newShow(q.screen, SW, SH, canvas.width, canvas.height, look), got = canvas.ctx.raster();
        let most = 0, sum = 0;
        for (let i = 0; i < want.length; i += 4) for (let k = 0; k < 3; k++) for (const under of [0, 255]) {
            const a = want[i + 3] / 255, d = Math.abs(want[i + k] * a + under * (1 - a) - got[i + k] - under * (1 - got[i + 3] / 255));
            most = Math.max(most, d);
            sum += d;
        }
        return [most, sum / (want.length / 4 * 6)];
    };
    await q.settle();
    return q;
}
const near = ([most, mean]) => most <= 2 && mean <= 1, figure = ([most, mean]) => most.toFixed(2) + ' at most, ' + mean.toFixed(3) + ' on average';
// Calls that pass pixels through the page, in all its canvases since the last time.
function passed(q) {
    const calls = [].concat(...q.canvases.map(c => c.ctx.calls.splice(0)));
    return calls.filter(c => c[0] === 'getImageData' || c[0] === 'putImageData').length;
}
const DITHER = (x, y) => [0, 170, 85, 255][(x & 1) + 2 * (y & 1)], LINES = (x, y) => x % 7 === 3 || y % 11 === 4 ? 0 : 255;
// A window of the page's own, of 70 x 100 CSS pixels of two device pixels each: its animation frames go to frames, its
// document's listeners to on, its own to own.
function popup(frames, on = {}, own = {}) {
    const body = {className: '', style: {}, classList: {toggle() {}}, append() {}};
    return {document: {hidden: false, head: {append() {}}, body, addEventListener(name, fn) { on[name] = fn; }}, closed: false, innerWidth: 70, innerHeight: 100, devicePixelRatio: 2,
        focus() {}, addEventListener(name, fn) { own[name] = fn; }, requestAnimationFrame(fn) { frames.push(fn); return 1; }, close() { this.closed = true; }};
}
// One that can record.
function filmedPage() {
    class MediaRecorder {
        static isTypeSupported() { return true; }
        constructor(stream) { this.stream = stream; }
        start() {} stop() { if (this.onstop) this.onstop(); } requestData() {}
    }
    return drawnPage({globals: {MediaRecorder}}, {window: {MediaRecorder}});
}
async function drawnChecks(ok) {
    // Each look and size against the loops, whole and by tiles; no pixel passes through the page, nor is one asked for.
    const looks = {plain: () => {}, warm: q => warm(q, 3), 'inverted, warm': q => q.button('invert').click(), 'transparent, inverted': q => q.button('clear').click(),
        transparent: q => q.button('invert').click(), 'plain again': q => { q.button('clear').click(); warm(q, 0); }};
    const warm = (q, v) => { const s = q.elements.find(e => e.tag === 'input' && e.max === '24'); s.listeners.pointerdown[0]({}); s.value = String(v); s.input(); q.handlers['document.pointerup']({}); };
    // (the last two just under the screen's own size, the second at its full width)
    for (const [tall, ratio, wide, k] of [[152, 2], [149, 2], [90, 2], [152, 4], [351, 1, 400], [400, 1, 400, 0.998]]) {
        const q = await drawnPage({tall, wide}, {ratio, storage: k ? {'grimoire.live.size': String(k)} : undefined});
        let by = q.window.now().byBrowser;
        const first = q.off(), size = q.view.width + ' x ' + q.view.height;
        ok('drawn by the browser: ' + SW + ' x ' + SH + ' shown at ' + size + ', the first picture: ' + figure(first) + ' from the loops\'', by && near(first));
        const worstOf = {}, opaque = [], clear = [];
        let bytes = 0, tiles = 0;
        for (const [name, choose] of Object.entries(looks)) {
            passed(q);
            q.seen.pixels = 0;
            const was = q.tally.read + q.tally.made;
            choose(q);
            await q.settle();
            const step = q.off();
            await q.draw(33, 57, 101, 64, LINES);
            await q.draw(0, 200, 240, 64, (x, y) => (x * 3 + y) & 255);
            await q.draw(130, 21, 64, 13, DITHER);
            tiles += 3;
            const now = q.off();
            by = by && q.window.now().byBrowser;
            worstOf[name] = [Math.max(step[0], now[0]), Math.max(step[1], now[1])];
            (/^transparent/.test(name) ? clear : opaque).push([passed(q), q.seen.pixels]);
            if (!/^transparent/.test(name)) bytes += q.tally.read + q.tally.made - was;
        }
        ok('drawn by the browser: at ' + size + ', each look, a step to it and three tiles in it: ' + Object.entries(worstOf).map(([k, v]) => k + ' ' + figure(v)).join('; '),
            by && Object.values(worstOf).every(near));
        ok('drawn by the browser: at ' + size + ', no pixel passes through the page (getImageData, putImageData: ' + opaque.map(v => v[0]).join() + ' times, ' + bytes +
            ' bytes); with transparent paper their bytes are copied (' + clear.map(v => v[0]).join() + '), none of them looked at', opaque.every(v => v.join() === '0,0') && bytes === 0 &&
            clear.every(v => v[0] > 0 && v[0] <= 8 && v[1] === 0));
        ok('drawn by the browser: at ' + size + ', ' + tiles + ' tiles decoded by the Worker, by a palette, none by the page after the first picture, every one let go of',
            q.seen.workers === 1 && q.seen.palette === tiles && q.seen.page === 0 && q.seen.closed === q.seen.made);
        // (the check's own check: the loops back, the same calls show)
        q.window.loops();
        passed(q);
        await q.draw(33, 57, 101, 64, DITHER);
        const loops = passed(q);
        ok('drawn by the browser: at ' + size + ', the loops in its place would show: ' + loops + ' such calls, ' + q.seen.pixels + ' pixels looked at; and the picture is right (' + figure(q.off()) + ')',
            loops >= 2 && q.seen.pixels > 1000 && near(q.off()));
    }
    // The palette's header is a PNG's: its checksums, its grays, and the rest of the bytes as they were.
    {
        const src = SOURCE.slice(SOURCE.indexOf('    const grayHeads = '), SOURCE.indexOf('    function presentSoon('));
        const grayPng = new Function(src + 'return grayPng;')(), b = pngOf(64, 3, Array.from({length: 192}, (_, i) => i)), out = grayPng(b), again = grayPng(pngOf(64, 3, new Uint8Array(192)));
        const p = Buffer.concat(out), chunk = at => ({name: p.toString('latin1', at + 4, at + 8), length: p.readUInt32BE(at), good: crcOf(p.subarray(at + 4, at + 8 + p.readUInt32BE(at))) === p.readUInt32BE(at + 8 + p.readUInt32BE(at))});
        const head = chunk(8), palette = chunk(33);
        ok('drawn by the browser: a gray PNG named by a palette of the 256 grays: two good chunks, the picture\'s bytes untouched, one header for a size', out.length === 2 && head.name === 'IHDR' && head.good && head.length === 13 &&
            p[24] === 8 && p[25] === 3 && palette.name === 'PLTE' && palette.good && palette.length === 768 && Array.from({length: 768}, (_, i) => p[41 + i] === Math.floor(i / 3)).every(Boolean) &&
            Buffer.compare(p.subarray(33 + 780), Buffer.from(b.subarray(33))) === 0 && again[0] === out[0]);
        const alpha = pngOf(8, 8, new Uint8Array(64)), one = pngOf(8, 8, new Uint8Array(64));
        alpha[25] = 4; one[24] = 1;
        ok('drawn by the browser: a PNG with opacity, of fewer bits or cut short stays as it is', [alpha, one, b.subarray(0, 20)].every(v => { const r = grayPng(v); return r.length === 1 && r[0] === v; }));
    }
    // A browser that cannot: the loops from the start, or from the moment a canvas fails. One whose pixels are read
    // with noise can, and draws the same picture.
    for (const [what, o, can] of [['a canvas takes the nearest pixel', {sharp: true}, false], ['it does, and pixels are read with noise', {sharp: true, noise: true}, false],
        ['levels come out 2.5 too dark', {rough: 2.5}, false], ['levels come out right, and are read with noise', {noise: true}, true]]) {
        const q = await drawnPage(o);
        await q.draw(33, 57, 101, 64, LINES);
        ok('drawn by the browser: ' + (can ? '' : 'not ') + 'where ' + what + ' (' + figure(q.off()) + ')', q.window.now().byBrowser === can && (q.seen.workers > 0) === can && (!can || near(q.off())));
    }
    // A screen whose double is a larger canvas than the browser makes: right all the same, just under its size too.
    for (const [tall, wide, can] of [[351, 400, false], [152, 182, true]]) {
        const q = await drawnPage({tall, wide, most: SW * SH * 2}, {ratio: 1});
        await q.draw(33, 57, 101, 64, LINES);
        ok('drawn by the browser: canvases of twice the screen at most, shown at ' + q.view.width + ' x ' + q.view.height + ': ' + (can ? 'by the browser' : 'by the loops') + ' (' + figure(q.off()) + ')', q.window.now().byBrowser === can && near(q.off()));
    }
    for (const op of ['drawImage', 'fillRect', 'clip']) {
        const q = await drawnPage();
        await q.draw(10, 10, 64, 64, DITHER);
        const before = q.off();
        // (each canvas in memory, as the look or the scale is laid, once)
        let failed = 0;
        const view = q.canvases[3];
        for (const c of q.canvases) if (c !== view && c.ctx.imageSmoothingQuality !== undefined && q.canvases.indexOf(c) > 5) {
            const was = c.ctx[op];
            c.ctx[op] = (...a) => { if (!failed) { failed++; throw new Error('lost'); } return was(...a); };
        }
        if (op === 'fillRect') q.button('invert').click();
        await q.draw(100, 100, 64, 64, LINES);
        const after = q.off();
        await q.draw(20, 180, 64, 64, DITHER);
        ok('drawn by the browser: ' + op + ' fails in a canvas: the loops from then on, and that picture is whole (' + figure(before) + '; ' + figure(after) + '; ' + figure(q.off()) + ')',
            failed === 1 && !q.window.now().byBrowser && near(before) && near(after) && near(q.off()));
    }
    // The Worker: without one, and with one that fails, each tile is decoded by the page and none is lost.
    for (const worker of ['none', 'throws', 'fails', 'refuses', 'deaf']) {
        const q = await drawnPage({worker});
        q.send(33, 57, 101, 64, LINES);
        q.send(130, 21, 64, 13, DITHER);
        await q.settle();
        const early = near(q.off());
        for (let i = 0; i < 5; i++) { q.advance(500); q.intervals.find(t => t.ms === 500).fn(); await q.settle(); }
        await q.draw(0, 200, 240, 64, (x, y) => (x * 3 + y) & 255);
        ok('drawn by the browser: a Worker that ' + worker + ': the tiles all the same' + (worker === 'deaf' ? ', 2 s late once' : '') + ' (' + figure(q.off()) + ', ' + q.seen.page + ' decoded by the page)',
            near(q.off()) && early === (worker !== 'deaf') && q.seen.page >= 3 && q.window.now().byBrowser && (worker === 'refuses' || q.seen.workers <= 1));
    }
    // The page held up or suspended with tiles at the Worker, twice: its timers run before the answers that came
    // meanwhile are read. The Worker stays. One that did answer and then no more: 2 s later its tiles all the same,
    // and a new one.
    {
        const q = await drawnPage(), check = () => q.intervals.find(t => t.ms === 500).fn(), first = q.seen.page;
        await q.draw(33, 57, 101, 64, DITHER);
        for (let i = 0; i < 2; i++) {
            check();
            q.seen.hold = true;
            for (let k = 0; k < 5; k++) await q.send(40 * k, 57 + i, 40, 64, LINES);
            for (let k = 0; k < 12; k++) await turn();
            check();
            q.advance(2600);
            check();
            q.seen.hold = false;
            for (const say of q.seen.late.splice(0)) say();
            await q.settle();
        }
        ok('drawn by the browser: the page held up for 2.6 s with 5 tiles at the Worker, twice: it stays, and none is decoded by the page (' + q.seen.workers + ' made, ' + (q.seen.page - first) + ' by the page)',
            q.seen.workers === 1 && q.seen.page === first && q.seen.stopped === 0 && near(q.off()));
        q.seen.hold = true;
        await q.send(130, 21, 64, 13, DITHER);
        await q.settle();
        const early = near(q.off());
        for (let i = 0; i < 5; i++) { q.advance(500); check(); await q.settle(); }
        const late = near(q.off()), here = q.seen.page - first;
        q.seen.hold = false;
        await q.draw(0, 200, 240, 64, DITHER);
        ok('drawn by the browser: a Worker that answers no more: its tile by the page 2 s later, the next by a new one (' + q.seen.workers + ' made, ' + (q.seen.page - first) + ' by the page)',
            !early && late && here === 1 && q.seen.page === first + 1 && q.seen.workers === 2 && q.seen.stopped === 1 && near(q.off()));
    }
    // Tiles for a page that nobody sees, by a tab in the back, a covered window of its own, a recording in the
    // back, and one that has no frames and is not told why: none is kept (but the last batch's, there).
    for (const how of ['the tab hidden', 'its own window covered', 'the tab hidden, recording', 'no frames come']) {
        const films = /recording/.test(how), on = {}, win = popup([], on);
        const q = await (films ? filmedPage() : drawnPage({}, {window: {open: () => null}}));
        if (films) { q.elements.find(e => e.className === 'ic ic-rec').click(); await q.settle(); }
        if (/window/.test(how)) {
            q.window.open = () => win;
            q.button('pip').click();
            win.document.hidden = true;
            on.visibilitychange();
        } else if (how !== 'no frames come') { q.document.hidden = true; q.handlers['document.visibilitychange'](); }
        const made = q.seen.made, most = [];
        for (let i = 0; i < 200; i++) {
            await q.send(40 * (i % 5), 40 * (i % 7), 40, 40, i & 1 ? LINES : DITHER);
            for (let k = 0; k < 10; k++) await turn();
            most.push(q.seen.made - q.seen.closed);
        }
        ok('drawn by the browser: 200 tiles while ' + how + ': ' + Math.max(...most) + ' kept at most, ' + (q.seen.made - q.seen.closed) + ' at the end',
            q.seen.made - made >= 400 && (how === 'no frames come' ? Math.max(...most) <= 1 : Math.max(...most) === 0));
        // (and shown again, the picture is right)
        if (/tab/.test(how)) { q.document.hidden = false; q.handlers['document.visibilitychange'](); }
        if (!/window/.test(how)) { await q.settle(); ok('drawn by the browser: and the picture after it, ' + how + ': ' + figure(q.off()), near(q.off())); }
    }
    // Transparent paper reads the picture back, and a read waits for what was drawn: never one of a canvas drawn on
    // less than 4 ms before, 16 for a whole page. What the tiles hold of the pen's ink stays till they show. A step
    // of the light reads nothing.
    for (const pip of [false, true]) {
        const q = await drawnPage({}, pip ? {pip: PIP, video: {readyState: 1}} : {}), v = pip && q.elements.find(e => e.className === 'pipvideo'), film = pip ? v.srcObject.canvas : q.view;
        if (pip) {
            Object.assign(v, {videoWidth: film.width, videoHeight: film.height});
            q.button('pictureInPicture').click();
            await q.settle(60);
        }
        q.button('clear').click();
        await q.settle(40);
        const waits = [];
        for (const c of q.canvases) {
            const draw = c.ctx.drawImage, read = c.ctx.getImageData;
            let at = -Infinity;
            c.ctx.drawImage = (...a) => { at = q.now; return draw(...a); };
            c.ctx.getImageData = (x, y, w, h) => { if (w * h > 1) waits.push(q.now - at); return read(x, y, w, h); };
        }
        await q.draw(0, 0, SW, SH, DITHER);
        await q.settle(40);
        const whole = waits.splice(0), first = pip ? 0 : q.off();
        const path = [], had = new Set();
        let n = 0, lost = 0, looked = 0, tiles = 0;
        await q.go(480, async t => {
            if (t % 4 === 0) {
                q.fast.push(packet([q.at(30 + n, 100, {down: n === 0})]));
                path.push([30 + n++, t]);
                await turn();
            }
            if (t % 48 === 20 && path.length > 24) {
                const upto = path[path.length - 16], ack = upto[1] + q.t;
                await q.send(30, 90, 128, 20, (x, y) => Math.abs(y - 100) <= 1 && x >= 30 && x <= upto[0] ? 0 : 255, (ack * 1000) >>> 0, 1, ack);
                for (let i = 0; i < 12; i++) await turn();
                tiles++;
            }
        }, () => {
            const p = pip ? film.ctx.raster() : stacked([q.view, q.canvases[5]]), w = film.width, k = w / SW;
            path.forEach(([x], i) => {
                const at = (Math.round(100 * film.height / SH) * w + Math.round(x * k)) * 4, dark = pip ? 255 - p[at] : p[at + 3];
                if (dark > 100) had.add(i);
                else if (had.has(i)) lost++;
                looked++;
            });
        });
        await q.settle(40);
        const where = pip ? ' in the floating video' : ' on the page';
        ok('drawn by the browser: transparent paper' + where + ', a whole page read back ' + whole.join() + ' ms after it was scaled, tiles ' + Math.min(...waits) + ' at least (' + waits.length + ' of ' + tiles + ')',
            whole.length === 1 && whole[0] >= 16 && waits.length >= tiles && waits.length <= tiles + 1 && Math.min(...waits) >= 4 && (pip || (near(first) && near(q.off()))) && q.window.now().byBrowser);
        ok('drawn by the browser: and of a line written on it meanwhile no part goes again (' + lost + ' of ' + looked + ' places looked at)', lost === 0 && had.size > 60 && tiles > 5);
        const reads = waits.length;
        warm(q, 9);
        await q.settle();
        q.button('invert').click();
        await q.settle();
        warm(q, 20);
        await q.settle();
        ok('drawn by the browser: a step of the light or the colors there reads none of it' + (pip ? '' : ' (' + figure(q.off()) + ')'), waits.length === reads && (pip || near(q.off())));
    }
    // The browser's drawing process ended: every canvas empty, nothing said. The tile stream is opened anew, once,
    // whether the tab shows or comes back, and the picture is whole; with nothing lost, or a browser that gives no
    // pixel back, never.
    for (const hidden of [false, true]) {
        const q = await drawnPage(), streams = () => q.fetches.filter(u => u === '/live/stream').length, check = () => { q.advance(500); q.intervals.find(t => t.ms === 500).fn(); };
        const see = on => { q.document.hidden = !on; q.handlers['document.visibilitychange'](); };
        await q.draw(33, 57, 101, 64, LINES);
        for (let i = 0; i < 5; i++) check();
        await q.run(600);
        const calm = streams();
        if (hidden) see(false);
        for (const c of q.canvases) if (c.ctx.raster) c.ctx.raster().fill(0);
        await q.draw(130, 21, 64, 13, DITHER);
        if (hidden) for (let i = 0; i < 3; i++) check();
        await q.run(600);
        const away = streams(), broken = q.off();
        if (hidden) see(true);
        else check();
        await q.run(600);
        const again = streams();
        q.tiles = q.readers['/live/stream'];
        q.tiles.push(helloOf(SW, SH));
        q.tiles.push(frame(5, new Uint8Array([0, 0, 255])));
        const p = q.screen.slice();
        await q.draw(0, 0, SW, SH, (x, y) => p[(y * SW + x) * 4]);
        for (let i = 0; i < 5; i++) check();
        await q.run(600);
        ok('drawn by the browser: its drawing process ended' + (hidden ? ' while the tab was hidden' : '') + ': the tile stream opened anew ' + (hidden ? 'as it shows' : 'at the next check') + ', once (' + [calm, away, again, streams()].join() + '), and the picture whole (' +
            figure(broken) + ' before; ' + figure(q.off()) + ')', calm === 1 && away === 1 && again === 2 && streams() === 2 && !near(broken) && near(q.off()) && q.window.now().byBrowser);
    }
    {
        const q = await drawnPage({most: 0});
        for (let i = 0; i < 10; i++) { q.advance(500); q.intervals.find(t => t.ms === 500).fn(); await q.run(60); }
        await q.run(600);
        ok('drawn by the browser: one that gives no pixel back has its stream left alone', q.fetches.filter(u => u === '/live/stream').length === 1);
    }
    // In video picture in picture, the tab in front and hidden (no animation frames then): the picture comes in the
    // floating video, by no pixel through the page.
    {
        const q = await drawnPage({}, {pip: PIP, video: {readyState: 1}}), v = q.elements.find(e => e.className === 'pipvideo'), film = v.srcObject.canvas;
        Object.assign(v, {videoWidth: film.width, videoHeight: film.height});
        q.button('pictureInPicture').click();
        await q.settle(60);
        const off = [];
        let calls = 0, sent = 0;
        for (const hidden of [false, true, false]) {
            q.document.hidden = hidden;
            q.handlers['document.visibilitychange']();
            await q.settle(40);
            passed(q);
            const n = q.of(film).length;
            await q.send(33, 57, 64, 64, hidden ? LINES : DITHER);
            for (let i = 0; i < 12; i++) await turn();
            await q.run(40);  // (no animation frame in it)
            calls += passed(q);
            sent += q.of(film).length > n;
            off.push(q.off(film));
        }
        ok('drawn by the browser: a tile while the video floats, the tab in front, hidden and in front again, with no animation frame: in a frame of the video each time (' + off.map(figure).join('; ') + '), no pixel through the page',
            sent === 3 && calls === 0 && off.every(near) && q.window.now().byBrowser);
    }
    // In a window of its own, with that window's animation frames.
    {
        const q = await drawnPage({}, {window: {open: () => null}}), frames = [], at = q.view.width;
        q.window.open = () => popup(frames);
        q.button('pip').click();
        const paint = async () => { for (let i = 0; i < 12; i++) await turn(); await q.run(2); for (const fn of frames.splice(0)) fn(q.now); await turn(); };
        await paint();
        await paint();
        passed(q);
        await q.send(33, 57, 101, 64, LINES);
        await paint();
        await q.send(130, 21, 64, 13, DITHER);
        await paint();
        const calls = passed(q);
        ok('drawn by the browser: in a window of its own (' + q.view.width + ' x ' + q.view.height + ', on the page ' + at + ' wide): ' + figure(q.off()) + ', no pixel through the page (' + calls + ')',
            q.view.width !== at && near(q.off()) && calls === 0 && q.window.now().byBrowser);
    }
    // A recording's picture, at the screen's own size: the look laid on the same way.
    {
        const q = await filmedPage();
        q.elements.find(e => e.className === 'ic ic-rec').click();
        await q.settle();
        const off = [], shown = q.canvases[2];
        let calls = 0;
        for (const act of [() => q.button('invert').click(), () => warm(q, 5), () => q.button('invert').click()]) {
            act();
            await q.settle();
            passed(q);
            await q.draw(33, 57, 101, 64, off.length & 1 ? DITHER : LINES);
            calls += passed(q);
            const want = oldRepaint(q.screen, q.window.now().look);
            off.push(shown.width === SW && shown.height === SH ? worstDrawn(shown.ctx.raster(), want) : 255);
        }
        ok('drawn by the browser: a recording\'s picture in three looks, the screen\'s own size: at most ' + Math.max(...off).toFixed(2) + ' from the loop\'s, no pixel through the page (' + calls + ')', Math.max(...off) <= 1 && calls === 0);
    }
    // The pen's frames while tiles come: none waits for a picture, none takes away ink that has shown.
    {
        const q = await drawnPage();
        await q.up();
        const out = q.pen.srcObject.canvas, path = [], dark = () => { const p = out.ctx.raster(); return path.map(([x, y]) => p[(Math.round(y * 0.75) * out.width + Math.round(x * 0.75)) * 4]); };
        // (each time the screen's picture is put together, but in an animation frame: when, and the frames sent by then)
        const drawn = [], rawCtx = q.canvases[1].ctx, draw = rawCtx.drawImage, paint = q.frame;
        let tiles = 0, painting = false;
        rawCtx.drawImage = (...a) => { if (!painting) drawn.push([q.now, q.sent.length]); return draw(...a); };
        q.frame = () => { painting = true; paint(); painting = false; };
        let n = 0, seen = 0, looked = 0, lost = 0;
        const had = new Set();  // (the places a frame has shown ink at)
        await q.go(480, async t => {
            if (t % 4 === 0) {
                const x = 30 + n, y = 100;
                q.fast.push(packet([q.at(x, y, {down: n === 0})]));
                path.push([x, y, t]);
                n++;
                await turn();
            }
            if (t % 48 === 20 && path.length > 24) {  // (the ink of 60 ms ago in a tile, vouched for)
                const upto = path[path.length - 16], ack = upto[2] + q.t;
                await q.send(30, 90, 128, 20, (x, y) => Math.abs(y - 100) <= 1 && x >= 30 && x <= upto[0] ? 38 : 255, (ack * 1000) >>> 0, 1, ack);
                for (let i = 0; i < 12; i++) await turn();
                tiles++;
            }
            if (q.sent.length === seen) return;
            seen = q.sent.length;
            for (const [i, v] of dark().entries()) {
                if (v < 150) had.add(i);
                else if (had.has(i)) lost++;
                looked++;
            }
        });
        await q.go(40);
        ok('drawn by the browser: a line written while its tiles come: over ' + q.sent.length + ' frames no part of it that has shown goes again (' + lost + ' of ' + looked + ' places looked at)',
            lost === 0 && had.size > 90 && tiles > 5 && q.on);
        const late = drawn.filter(([at, sent]) => q.sent[sent] && q.sent[sent].at === at).length, behind = drawn.filter(([at, sent]) => q.sent[sent - 1] && at - q.sent[sent - 1].at <= 1).length;
        ok('drawn by the browser: a tile\'s picture is begun behind a frame of the pen, not before it, where that would wait for it (' + drawn.length + ' of ' + tiles + ' outside an animation frame: ' + late + ' before a frame, ' + behind +
            ' behind one)', late === 0 && drawn.length >= 4 && behind === drawn.length);
        const end = worstDrawn(out.ctx.raster(), stacked([q.canvases[3], q.canvases[5], q.canvases[4]]));
        ok('drawn by the browser: and at its end the video has the canvases\' pixels (at most ' + end.toFixed(2) + ' off)', end < 0.01);
    }
    // After a page turn the pen's next frame leaves the browser its drawing: longer for a view near the screen's own
    // size, longer still for one that takes a copy twice as large, and for both halves where it comes in two batches.
    for (const [wide, tall, k, halves, least] of [[182, 152, 0, 1, 12], [400, 400, 0.98, 1, 30], [400, 400, 0.98, 2, 30], [400, 400, 0.998, 1, 84]]) {
        const q = await drawnPage({tall, wide}, {ratio: k ? 1 : 2, storage: k ? {'grimoire.live.size': String(k)} : undefined});
        await q.up();
        let x = 40, gap = 0;
        const write = ms => q.go(ms, async t => { if (t % 4 === 0) { q.fast.push(packet([q.at(x++, 100, {down: x === 41})])); await turn(); } });
        await write(120);
        const calm = Math.max(...q.sent.slice(-10).map((f, i, all) => i ? f.at - all[i - 1].at : 0));
        for (let i = 0; i < halves; i++) {
            await q.send(0, i * SH / halves, SW, SH / halves, DITHER);
            for (let j = 0; j < 12; j++) await turn();
            if (i < halves - 1) await write(8);
        }
        const from = q.sent.length;
        await write(130);
        for (let i = from; i < q.sent.length; i++) gap = Math.max(gap, q.sent[i].at - q.sent[i - 1].at);
        ok('drawn by the browser: a page turned in ' + halves + ' while the pen writes, shown at ' + q.view.width + ' x ' + q.view.height + ': its next frame after ' + gap + ' ms (' + calm + ' before)',
            calm <= 8 && gap >= least && gap <= least + 12 && near(q.off()));
    }
}

// The readout's ages (#641): what a pause is not, whatever hides the page meanwhile, and what still is late.
async function agesChecks(ok) {
    const meterOf = q => q.elements.find(e => e.tag === 'output').textContent.split(' | ').map(t => (t.match(/[\d.]+/g) || []).map(Number));
    const start = async (more = {}) => {
        const q = await writing(SAFARI, Object.assign({respond: (url, now) => url === '/live/time' ? {ok: true, json: async () => ({ms: (now + 5000) >>> 0})} : null}, more));
        q.elements.find(e => e.textContent === 'latency').click();
        await q.go(60);
        let n = 0;
        // (stall: what the pen does meanwhile comes at once at its end)
        q.write = async (ms, state = 1, stall = false) => {
            const held = [];
            await q.go(ms, async now => {
                if (now % 4 === 0) held.push(q.at(60 + n++ % 80, 60, {state}));
                if (held.length && !stall) { q.fast.push(packet(held.splice(0))); await turn(); }
            });
            if (held.length) { q.fast.push(packet(held)); await turn(); }
        };
        q.hide = hidden => { q.document.hidden = hidden; q.handlers['document.visibilitychange'](); };
        return q;
    };
    for (const pip of [false, true]) for (const when of ['as the pen goes', 'before it goes', 'after it has gone', 'never']) for (const goes of [true, false]) {
        const q = await start(pip ? {pip: PIP, video: {readyState: 1}} : {});
        if (pip) {
            const v = q.elements.find(e => e.className === 'pipvideo');
            Object.assign(v, {videoWidth: v.srcObject.canvas.width, videoHeight: v.srcObject.canvas.height});
            q.button('pictureInPicture').click();
            await q.go(40);
        }
        await q.write(200);
        if (when === 'before it goes') { q.hide(true); await q.write(60); }
        if (when === 'as the pen goes') q.hide(true);
        if (goes) await q.off();
        else await q.write(4);
        if (when === 'after it has gone') { await q.go(100); q.hide(true); }
        await q.go(300);
        q.advance(15000);
        if (when !== 'never') q.hide(false);
        await q.write(200);
        await q.go(40);
        const worst = meterOf(q)[0][2];
        ok('ages: the pen ' + (goes ? 'away' : 'still') + ' for 15 s, ' + (pip ? 'in picture in picture' : 'on the page') + ', the tab hidden ' + when + ': the oldest is ' + worst + ' ms', worst < 30);
        await q.write(90, 1, true);
        await q.go(40);
        ok('ages: and samples up to 90 ms late then still count (' + meterOf(q)[0][2] + ' ms)', meterOf(q)[0][2] >= 80 && meterOf(q)[0][2] < 130);
    }
    // In a window of its own that another covers: shown again, brought back by this tab's button, or closed. And one
    // never covered: what waited while it was closed still counts.
    for (const [how, covered] of [['shown again', true], ['brought back', true], ['closed', true], ['brought back', false]]) {
        const frames = [], on = {}, own = {}, q = await start({window: {open: () => null}}), win = popup(frames, on, own);
        // (its frames, while it is not covered)
        const write = async (ms, stall) => {
            const held = [];
            await q.go(ms, async now => {
                if (now % 16 === 0 && !win.document.hidden) for (const fn of frames.splice(0)) fn(q.now);
                if (now % 4 === 0) held.push(q.at(60 + now % 80, 60, {state: 1}));
                if (held.length && !stall) { q.fast.push(packet(held.splice(0))); await turn(); }
            });
            if (held.length) { q.fast.push(packet(held)); await turn(); }
        };
        q.window.open = () => win;
        q.button('pip').click();
        await turn();
        await write(300);
        const before = meterOf(q)[0][2];
        win.document.hidden = covered;
        if (covered) on.visibilitychange();
        await write(covered ? 200 : 90, !covered);
        if (covered) { await q.off(); await q.go(100); q.advance(15000); }
        if (how === 'shown again') { win.document.hidden = false; on.visibilitychange(); }
        else if (how === 'brought back') q.button('pip').click();
        else own.pagehide();
        await turn();
        await write(200);
        await q.go(60);
        const after = meterOf(q)[0][2];
        ok('ages: a window of its own ' + (covered ? 'covered for 15 s and then ' : 'never covered, the last samples 90 ms late, ') + how + ': the oldest is ' + after + ' ms (' + before + ' before)', before < 40 && (covered ? after < 40 : after >= 80 && after < 130));
    }
    // The Kindle asleep, or a password typed on it, before a batch has vouched for the last stroke: the one that does
    // once it is back waited for that.
    for (const state of [1, 4]) for (const by of ['tiles', 'fast']) {
        const q = await start(), tile = async t => { q.tiles.push(tileOf(10, 10, 40, 40)); q.tiles.push(batch((t * 1000) >>> 0, 1, t)); for (let i = 0; i < 6; i++) await turn(); await q.go(40); };
        await q.write(200, 2);
        const last = q.now + q.t;
        await q.go(60);
        await tile(last);
        const first = meterOf(q)[1].join();
        await q.write(100, 2);
        const touch = q.now + q.t;
        q[by].push(frame(5, new Uint8Array([state, 0, 255])));
        await turn();
        await q.go(200);
        q.advance(15000);
        q[by].push(frame(5, new Uint8Array([0, 0, 255])));
        await turn();
        await tile(touch);
        ok('ages: a stroke vouched for only after 15 s of the Kindle\'s state ' + state + ' (told on the ' + (by === 'fast' ? 'pen\'s' : 'tiles\'') + ' stream): the pictures\' ages stay (' + meterOf(q)[1].join() + ')', meterOf(q)[1].join() === first);
        await q.write(100, 2);
        const again = q.now + q.t;
        await q.go(200);
        await tile(again);
        ok('ages: and a stroke after it 200 ms on its way counts (' + meterOf(q)[1].join() + ')', meterOf(q)[1][2] >= 200 && meterOf(q)[1][2] < 260);
    }
    // A picture's: a batch counts when the pen's touch is in it, not for the pen as it went.
    {
        const q = await start(), tile = async t => { q.tiles.push(tileOf(10, 10, 40, 40)); q.tiles.push(batch((t * 1000) >>> 0, 1, t)); for (let i = 0; i < 6; i++) await turn(); await q.go(40); };
        await q.write(200, 2);
        const last = q.now + q.t;
        await q.go(60);
        await tile(last);
        const first = meterOf(q)[1].join();
        await q.write(200);
        await q.off();
        const went = q.now + q.t;
        q.advance(15000);
        await tile(went);
        ok('ages: a picture for something else 15 s after the pen went, which names its last sample: the pictures\' ages stay (' + first + ')', meterOf(q)[1].join() === first && meterOf(q)[1][2] >= 60 && meterOf(q)[1][2] < 90);
        await q.write(100, 2);
        const touch = q.now + q.t;
        q.hide(true);
        await tile(touch);
        q.advance(15000);
        q.hide(false);
        await q.go(40);
        ok('ages: nor does one that came while the tab was hidden (' + meterOf(q)[1].join() + ')', meterOf(q)[1].join() === first);
        await q.write(100, 2);
        const again = q.now + q.t;
        await q.go(200);
        await tile(again);
        ok('ages: one that was 200 ms on its way does (' + meterOf(q)[1].join() + ')', meterOf(q)[1][2] >= 200 && meterOf(q)[1][2] < 260);
    }
    // The clocks compared again every 30 s: the round's best once it is over, the clock before it till then.
    {
        let slow = 0, q = null;
        const answer = (url, now) => {
            if (url !== '/live/time') return null;
            const wait = slow-- === 8 ? 87 : 1;  // (the first of eight 87 ms on its way there, as was once measured)
            if (q) q.advance(wait);
            return {ok: true, json: async () => { for (let i = 0; q && i < 25; i++) await turn(); return {ms: now + (q ? wait : 0) + 5000}; }};
        };
        q = await start({respond: answer});
        await q.write(200);
        const before = meterOf(q)[0][2], asked = q.fetches.filter(u => u === '/live/time').length, due = q.timers.filter(t => t.ms === 30000 && !t.ran);
        slow = 8;
        for (const t of due) { t.ran = true; t.fn(); }
        await q.write(400);  // (samples counted between its answers, and after them)
        const after = meterOf(q), n = q.fetches.filter(u => u === '/live/time').length - asked;
        ok('ages: a round of the clock (' + n + ' requests) whose first answer was 87 ms on its way leaves the ages as they are (' + before + ' ms at most before it, ' + after[0][2] + ' after)',
            due.length === 1 && n === 8 && after[0][2] <= before + 5);
    }
}

// The line's end drawn ahead (#635), in the page: on its canvases (Chrome), in the pen's video (Safari) and in video
// picture in picture, each the canvas whose drawing is what is seen (o.at(q)).
const PIP = {width: 60, height: 80, addEventListener() {}};
const PLACES = {
    canvases: {ua: OTHERS.Chrome, at: q => q.canvases[5], dot: q => q.canvases[4]},
    'pen video': {ua: [SAFARI], at: q => q.pen.srcObject.canvas},
    'video PiP': {ua: OTHERS.Chrome, pip: true, at: q => q.elements.find(e => e.className === 'pipvideo').srcObject.canvas},
    'video PiP in Safari': {ua: [SAFARI], pip: true, at: q => q.elements.find(e => e.className === 'pipvideo').srcObject.canvas}};
// A page in that place, the pen near, its choice of how far ahead `ahead` ms.
async function placed(place, ahead, more = {}) {
    const q = await writing(place.ua[0], Object.assign({vendor: place.ua[1], pixels: 'drawn', storage: {'grimoire.live.ahead': String(ahead)}},
        place.pip && {pip: PIP, video: {readyState: 1}}, more));
    if (place.pip) {
        const v = q.elements.find(e => e.className === 'pipvideo');
        Object.assign(v, {videoWidth: v.srcObject.canvas.width, videoHeight: v.srcObject.canvas.height});
        q.button('pictureInPicture').click(); await turn(); await q.go(40);
    }
    await q.up();
    q.seen = place.at(q);
    q.k = q.seen.width / SW;
    // The pen drawing on: a sample every 4 ms from (x, y), dx, dy each; each(now, the newest sample's x) every ms.
    q.draws = async (ms, x, y, dx, dy, each, first = true) => {
        let n = 0;
        await q.go(ms, async now => {
            if (now % 4 === 0) { q.fast.push(packet([q.at(Math.round(x + n * dx), Math.round(y + n * dy), {down: first && n === 0})])); n++; await turn(); }
            if (each) each(now, Math.round(x + (n - 1) * dx));
        });
        return [Math.round(x + (n - 1) * dx), Math.round(y + (n - 1) * dy)];
    };
    // Where the line drawn last ends, in the screen's pixels: the furthest lineTo of the last draw.
    q.end = () => { const c = q.seen.ctx.calls, from = c.map(k => k[0]).lastIndexOf(place.pip || q.pen ? 'putImageData' : 'clearRect'); return Math.max(-1, ...c.slice(place.pip ? 0 : from).filter(k => k[0] === 'lineTo').map(k => k[1])); };
    return q;
}
async function guessChecks(ok) {
    // A stroke whose samples stop for good in the middle of it: its end was drawn ahead of the newest sample, and
    // within an eighth of a second it is where the samples have it, no pixel of the guess left, and nothing runs.
    // With the dot at its end and without.
    for (const [name, place, dotted] of Object.entries(PLACES).flatMap(([n, p]) => [[n, p, true], [n, p, false]])) {
        const run = async ahead => {
            const q = await placed(place, ahead);
            if (!dotted) { q.elements.find(e => e.textContent === 'pen').click(); await q.go(20); }
            q.seen.ctx.calls.length = 0;
            let past = -99, gone = 0;
            const [x] = await q.draws(160, 40, 100, 3, 1, (now, newest) => { past = Math.max(past, q.end() - newest); });
            const lines = () => q.seen.ctx.calls.filter(k => k[0] === 'lineTo');
            const from = q.now;
            await q.go(600, () => { const l = lines(); if (l[l.length - 1][1] > x + 0.001) gone = q.now - from; });  // (the last ms it was still there)
            const timers = q.timers.filter(t => !t.ran && t.ms < 900).length;
            return {past, gone, pixels: Array.from(q.seen.ctx.raster()), dot: place.dot ? Array.from(place.dot(q).ctx.raster()) : [], out: q.raf.length + timers};
        };
        const on = await run(8), off = await run(0);
        const most = (a, b) => a.reduce((m, v, i) => Math.max(m, Math.abs(v - b[i])), 0), left = Math.max(most(on.pixels, off.pixels), most(on.dot, off.dot));
        ok('guess, ' + name + (dotted ? '' : ', the dot off') + ': the line drawn ' + on.past.toFixed(1) + ' px past the newest sample (4.5 to 6 are 8 ms), none with 0 (' + off.past.toFixed(1) +
            '); its samples stopped for good, it ends at the last of them ' + on.gone + ' ms on, no pixel left (' + left.toFixed(2) + ' of 255 off at most) and nothing out (' + on.out + ')',
            on.past > 2 && on.past < 7 && off.past <= 0.001 && on.gone > 60 && on.gone <= 125 && off.gone === 0 && left < 0.01 && on.out === 0);
    }
    // While it moves: a pen that whips to and fro and stops dead leaves nothing beside its line at any frame (the
    // canvas is the picture with this draw's ink alone): each frame's pixels are those of a page drawn whole then.
    // With the dot over it and without.
    for (const [name, dotted] of ['pen video', 'video PiP', 'video PiP in Safari'].flatMap(n => [[n, true], [n, false]])) {
        const q = await placed(PLACES[name], 10, {source: SOURCE.replace('const pvid = {', 'window.parts = {vpip, get pvid() { return pvid; }, draw: videoDraw, get at() { return pen; }};\n    const pvid = {')
            .replace('    function videoDraw(t, c, until, at) {', '    function videoDraw(t, c, until, at) {\n        if (window.drawn) window.drawn(t, until, at);')});
        const c = q.seen.ctx, parts = q.window.parts, t = PLACES[name].pip ? parts.vpip : parts.pvid;
        if (!dotted) { q.elements.find(e => e.textContent === 'pen').click(); await q.go(20); }
        let worst = 0, frames = 0, last = null;
        q.window.drawn = (which, until, at) => { if (which === t) last = [until, at]; };
        const whole = () => {
            if (!last) return;
            const [until, at] = last, piece = Float32Array.from(c.raster());
            last = null;
            q.window.drawn = null;
            t.whole = true;
            parts.draw(t, c, until, at);
            q.window.drawn = (which, u, a) => { if (which === t) last = [u, a]; };
            const now = c.raster();
            for (let i = 0; i < now.length; i++) worst = Math.max(worst, Math.abs(now[i] - piece[i]));
            frames++;
        };
        let x = 60, y = 90;
        for (const [dx, dy, ms] of [[6, 0, 60], [-6, 1, 60], [0, 5, 40], [0, 0, 40], [5, -5, 50], [-7, 2, 60], [0, 0, 60]])
            [x, y] = await q.draws(ms, x, y, dx, dy, whole, x === 60 && y === 90);
        ok('guess, ' + name + ': to and fro, dead stops and corners at 10 ms' + (dotted ? '' : ', the dot off') + ': every one of ' + frames + ' frames has the pixels of one drawn whole (' + worst.toFixed(2) + ' of 255 off at most)', frames > 20 && worst <= 1.01);
    }
    // A highlighter: where the guess joins its line, and all along it, no pixel darker than one layer of it; white ink
    // goes no further than its samples.
    for (const [tool, opacity, what] of [[4, 0.4, 'a highlighter'], [0, 1, 'white ink']]) {
        const q = await placed(PLACES.canvases, 8);
        const style = styleOf(tool, opacity, SW, SH);
        if (tool === 0) style[5 + 2] = 1;  // (white)
        q.fast.push(style); await turn();
        let dark = 0, past = -99, frames = 0;
        await q.draws(200, 40, 100, 3, 0, (now, newest) => {
            frames++;
            const p = q.seen.ctx.raster();
            for (let i = 3; i < p.length; i += 4) dark = Math.max(dark, p[i]);
            const ends = q.canvases.flatMap(c => c.ctx.calls.filter(k => k[0] === 'lineTo').slice(-1)).map(k => k[1]);
            past = Math.max(past, Math.max(...ends) - newest);
        });
        if (tool === 4) ok('guess: ' + what + ' of ' + opacity + ' is drawn ahead too (' + past.toFixed(1) + ' px), and no pixel of ' + frames + ' looks at it is darker than one layer of it (' + (dark / 255).toFixed(3) + ')',
            past > 2 && dark > 90 && dark <= opacity * 255 + 0.51);
        else ok('guess: ' + what + ' is never past its samples (' + past.toFixed(1) + ' px)', past <= 0.001 && dark > 200);
    }
    // On a link whose bursts are held for (ten samples every 20 ms), 8 ms ahead: white ink, of which nothing is guessed, grows as evenly as
    // with 0, its samples held for all of the hold, and so does black; the pen away for 1.2 or 3 s between words loses neither.
    // And the readout says how long the samples are held: the hold, less what the line runs ahead.
    for (const [name, place] of [['canvases', PLACES.canvases], ['pen video', PLACES['pen video']]]) {
        const run = async (ahead, white, away) => {
            const asks = [], q = await writing(place.ua[0], {vendor: place.ua[1], storage: {'grimoire.live.ahead': String(ahead)}, window: {asks}, source: SOURCE.replace('playout = new Playout();', `playout = window.playout = new Playout();
                window.ink = ink;
                Object.defineProperty(playout, 'clock', {value(now, by) { const t = Playout.prototype.clock.call(playout, now, by); if (by !== null && t < Infinity) window.asks.push({now, t, newest: playout.newest, hold: playout.delay}); return t; }});`)});
            q.elements.find(e => e.textContent === 'latency').click();
            const look = styleOf(0, 1, SW, SH);
            if (white) look[5 + 2] = 1;
            q.fast.push(look); await turn();
            let n = 0, wait = [], was = null, off = [], holds = [], said = '';
            const word = async ms => {
                const from = q.now;
                let first = true;
                was = null;
                await q.go(ms, async now => {
                    const into = now - from;
                    if (into % 2 === 0 && into < ms - 40) { wait.push(q.at(30 + (n++ >> 2) % 150, 60, {state: into < 20 ? 1 : 2, down: into === 20})); }
                    if (into % 20 === 0 && wait.length) { q.fast.push(packet(wait.splice(0))); await turn(); }
                    for (const a of asks.splice(0)) {
                        if (first) { holds.push(a.hold); first = false; }
                        const end = Math.min(a.t, q.window.ink.guessed ? a.t : a.newest);  // (where the ink ends)
                        if (was && into > 60 && into < ms - 60 && (away ? into < 240 : into > 1500)) off.push(end - was.end - (a.now - was.now));
                        was = {end, now: a.now};
                    }
                    if (into === ms - 60) said = q.elements.find(e => e.tag === 'output').textContent.match(/playout: ([\d.]+)/)[1];
                });
            };
            await word(2500);
            if (away) { off = []; q.fast.push(packet([q.at(60, 60, {state: 0})])); await turn(); await q.go(away); asks.length = 0; await word(500); }
            return {rms: Math.sqrt(off.reduce((a, e) => a + e * e, 0) / off.length), said: Number(said), hold: q.window.playout.delay, back: holds[1]};
        };
        const got = {white0: await run(0, true), white: await run(8, true), black: await run(8, false), after12: await run(8, false, 1200), after3: await run(8, false, 3000)};
        const said = k => got[k].rms.toFixed(2);
        ok('guess, ' + name + ': on a link of bursts the end of white ink grows as evenly with 8 as with 0 (steps ' + said('white') + ' and ' + said('white0') + ' ms off), as black does (' + said('black') + ')',
            got.white.rms < 1.5 && Math.abs(got.white.rms - got.white0.rms) < 0.1 && got.black.rms < 1.5);
        ok('playout, ' + name + ': the pen back after 1.2 and 3 s, the hold is ' + got.after12.back.toFixed(1) + ' and ' + got.after3.back.toFixed(1) + ' ms at the first draw, and that word\'s first quarter second is as even (' + said('after12') + ' and ' + said('after3') + ' ms off)',
            got.after12.back > 10 && got.after3.back > 10 && got.after12.rms < 1.5 && got.after3.rms < 1.5);
        ok('playout, ' + name + ': the readout says how long samples are held: ' + got.white0.said + ' ms with 0, ' + got.black.said + ' with 8, ' + got.white.said + ' in white with 8',
            got.white0.said > 10 && Math.abs(got.white0.said - got.white0.hold) < 1 && Math.abs(got.black.said - (got.black.hold - 8)) < 1 && Math.abs(got.white.said - got.white.hold) < 1);
    }
    // Never in a recording: its picture has the dot at the samples' own places, no line at all; the same dot drawn
    // ahead on the page.
    {
        class Recorder {
            static isTypeSupported(t) { return /^video\/mp4/.test(t); }
            start() {}
            stop() {}
        }
        for (const name of ['canvases', 'pen video', 'video PiP']) {
            const q = await placed(PLACES[name], 10, {globals: {MediaRecorder: Recorder}, window: {MediaRecorder: Recorder}});
            q.elements.find(e => e.className === 'ic ic-rec').click();
            await turn();
            const film = q.canvases.filter(c => c.ctx.calls.some(k => k[0] === 'arc') || c === q.canvases[6]).find(c => c === q.canvases[6]);
            film.ctx.calls.length = 0;
            let looks = 0, most = -99, marks = 0, page = -99;
            const arcs = c => c.ctx.calls.filter(k => k[0] === 'arc').slice(-1).map(k => k[1] / (c.width / SW) - 0.5);
            await q.draws(200, 40, 100, 3, 0, (now, newest) => {
                looks++;
                const [f] = arcs(film), [p] = arcs(name === 'canvases' ? q.canvases[4] : q.seen);
                if (f !== undefined) { most = Math.max(most, f - newest); marks++; }
                if (p !== undefined && looks > 40) page = Math.max(page, p - newest);
                if (now % 64 === 0) q.elements.filter(e => e.className === 'swatch')[(now >> 6) % 5].click();  // (a dot of another color: drawn anew there too)
            });
            ok('guess: never in a recording (' + name + '): over ' + marks + ' looks at it the dot is ' + most.toFixed(1) + ' px past the newest sample at most, the page\'s ' + page.toFixed(1) + '; no line in it',
                marks > 100 && most <= 0.001 && page > 2 && !film.ctx.calls.some(k => k[0] === 'lineTo' || k[0] === 'moveTo'));
        }
        // The page makes no still picture of its own and copies none; what a browser itself saves or copies of the
        // page is the picture under the pointer, and that is the view: the quick ink and the dot let the pointer through.
        const css = fs.readFileSync(path.join(__dirname, '../web/live.css'), 'utf8');
        ok('guess: no still picture or copy is made from what has it', !/toBlob|toDataURL|convertToBlob|ClipboardItem|navigator\.clipboard|ImageCapture|grabFrame/.test(SOURCE) &&
            /\.stage \.pen\{[^}]*pointer-events:none/.test(css) && /\.stage \.penvideo\{[^}]*pointer-events:none/.test(css));
    }
    // What ends it at once, in the middle of a quick stroke: the next draw has none, and none comes until a stroke
    // after it. undo: the page back as it was.
    const ends = {
        'a password typed on the Kindle, or a pause': q => { q.tiles.push(frame(5, new Uint8Array([4, 0, 255]))); },
        'the Kindle asleep': q => { q.tiles.push(frame(5, new Uint8Array([1, 0, 255]))); },
        'a new ink epoch': q => { q.fast.push(helloOf(SW, SH, 2)); },
        'the pen stream dropped': q => { q.fast.end(); },
        'the pen lifted': q => { q.fast.push(packet([q.at(160, 100, {state: 1})])); },
        'the pen away': q => { q.fast.push(packet([q.at(160, 100, {state: 0})])); },
        'samples lost': q => { q.fast.push(packet([q.at(160, 100, {gap: true})])); }};
    for (const [name, place] of [['canvases', PLACES.canvases], ['pen video', PLACES['pen video']]]) {
        const bad = [];
        for (const [what, act] of Object.entries(ends)) {
            const got = [];
            for (const ahead of [10, 0]) {
                const q = await placed(place, ahead), ink = q.canvases[5], dot = q.canvases[4];
                await q.draws(120, 40, 100, 4, 0);
                const sum = () => [ink, dot].concat(q.on ? q.pen.srcObject.canvas : []).map(c => c.ctx.raster().reduce((a, v) => (a * 31 + Math.round(v * 8)) % 1e9, 7)).join();
                const before = sum();
                act(q);
                for (let i = 0; i < 5; i++) await turn();
                await q.go(32);
                got.push([before, sum()]);
            }
            if (got[0][0] === got[1][0] || got[0][1] !== got[1][1]) bad.push(what);
        }
        ok('guess, ' + name + ': gone two frames on, the canvases those of a page without it, after ' + Object.keys(ends).join(', ') + (bad.length ? ' (NOT: ' + bad + ')' : ''), bad.length === 0);
    }
    // Samples that come while the Kindle shows no page: nothing is drawn ahead, and after it is back it is.
    {
        const q = await placed(PLACES.canvases, 10);
        let paused = -99, back = -99;
        q.tiles.push(frame(5, new Uint8Array([4, 0, 255]))); await turn();
        q.seen.ctx.calls.length = 0;
        await q.draws(120, 40, 100, 3, 0, (now, newest) => { paused = Math.max(paused, q.end() - newest); });
        q.tiles.push(frame(5, new Uint8Array([0, 0, 255]))); await turn();
        await q.draws(120, 130, 140, 3, 0, (now, newest) => { back = Math.max(back, q.end() - newest); });
        ok('guess: a stroke while the Kindle is paused is not drawn ahead (' + paused.toFixed(1) + ' px), one after it is (' + back.toFixed(1) + ')', paused <= 0.001 && back > 2);
    }
    // The tab hidden in the middle of it, picture in picture floating: its next frame has the line to the last sample.
    for (const name of ['video PiP', 'video PiP in Safari']) {
        const q = await placed(PLACES[name], 10);
        const [x] = await q.draws(120, 40, 100, 4, 0);
        const had = q.end() - x;
        q.document.hidden = true;
        q.seen.ctx.calls.length = 0;
        await q.run(40);
        const alone = q.end() - x;
        ok('guess, ' + name + ': the tab hidden, the frame after it has none though no sample comes (' + had.toFixed(1) + ' px before, ' + alone.toFixed(1) + ' after)', had > 2 && Math.abs(alone) < 0.001);
    }
    // On a link whose bursts are held for (five samples every 20 ms): a hidden tab's picture in picture shows all of a
    // burst as it comes, as before, and nothing of it is taken back when the tab shows again.
    for (const name of ['video PiP', 'video PiP in Safari']) {
        const q = await placed(PLACES[name], 0, {source: SOURCE.replace('playout = new Playout();', 'playout = window.playout = new Playout();')});
        let n = 0;
        const burst = async () => { const to = q.now + q.t; q.fast.push(packet([16, 12, 8, 4, 0].map(d => Object.assign(q.at(20 + (n++ >> 1), 100, {down: n === 1}), {t: to - d})))); for (let i = 0; i < 4; i++) await turn(); };
        await q.go(700, async now => { if (now % 20 === 0) await burst(); });
        const newest = () => 20 + ((n - 1) >> 1), end = () => { const l = q.seen.ctx.calls.filter(k => k[0] === 'lineTo'); return l.length ? l[l.length - 1][1] : -1; };
        const hold = q.window.playout.delay;
        q.document.hidden = true;
        await q.run(20 - q.now % 20);
        await burst();
        const all = newest() - end();
        q.document.hidden = false;
        let back = 0;
        const had = end();
        await q.go(20, async now => { if (now % 4 === 1) q.elements.find(e => e.className === 'swatch').click(); back = Math.max(back, had - end()); });
        ok('pip, ' + name + ': where bursts are held for (' + hold.toFixed(0) + ' ms) the tab hidden has all of one as it comes (' + all.toFixed(1) + ' px behind it), and the tab shown again takes none back (' + back.toFixed(1) + ')',
            hold > 8 && Math.abs(all) < 0.001 && back < 0.001);
    }
    // The choice: beside the figures, there only while they show, kept in this browser, taken at the next draw.
    {
        const store = {}, q = await writing(SAFARI, {storage: store, source: SOURCE.replace('playout = new Playout();', 'playout = window.playout = new Playout();')});
        const box = q.elements.find(e => e.className === 'latency'), choice = q.elements.filter(e => e.tag === 'select').find(e => e.value === '8');
        const hidden = box.hidden, latency = q.elements.find(e => e.textContent === 'latency');
        const options = choice.kids.map(o => o.value + '=' + o.textContent).join();
        latency.click();
        const shows = !box.hidden;
        choice.value = '6'; choice.change();
        const six = q.window.playout.reach, kept = JSON.stringify(store);
        const again = await writing(SAFARI, {storage: store, source: SOURCE.replace('playout = new Playout();', 'playout = window.playout = new Playout();')});
        latency.click();
        ok('guess: the choice is with the latency figures, hidden until they show, 8 at first: ' + options + '; 6 taken and kept (' + kept + ')', hidden && shows && box.hidden && box.kids.some(k => k.kids.includes(choice)) &&
            options === '0=0 ms,6=6 ms,8=8 ms,10=10 ms' && six === 6 && again.window.playout.reach === 6 && again.elements.filter(e => e.tag === 'select').some(e => e.value === '6'));
    }
}

module.exports = async function browserChecks(ok) {
    // A real pop-out moves the same live DOM, rather than making a second client/video.
    {
        const {LivePopout} = require('../web/live.js');
        const made = [];
        function node(tag) {
            const n = {tag, children: [], parent: null, style: {}, className: '',
                append(...items) { for (const item of items) { if (item.parent) item.parent.children.splice(item.parent.children.indexOf(item),1); this.children.push(item); item.parent=this; } },
                replaceWith(item) { const p=this.parent; const i=p.children.indexOf(this); if(item.parent)item.parent.children.splice(item.parent.children.indexOf(item),1);p.children[i]=item;item.parent=p;this.parent=null; },
                addEventListener(type,fn) {this[type]=fn;}, cloneNode() {return node(tag);} };
            made.push(n); return n;
        }
        const style=node('style');
        const doc={title:'Live',body:node('body'),head:node('head'),createElement:node,querySelectorAll:()=>[style]};
        const root=node('live'),canvas=node('canvas');root.append(canvas);doc.body.append(root);
        let child,changes=0,opens=0;
        const opener={open() {opens++;child={document:{head:node('head'),body:node('body')},closed:false,
            focus(){},addEventListener(type,fn){this[type]=fn;},close(){this.closed=true;if(this.pagehide)this.pagehide();}};return child;}};
        const pop=new LivePopout(opener,doc,root,{popoutActive:'Open',popoutReturn:'Back'},()=>changes++);
        ok('pop-out: moves the one live canvas and leaves only a placeholder in the main tab',pop.open() && child.document.body.children[0]===root && root.children[0]===canvas && !doc.body.children.includes(root));
        ok('pop-out: copies styles without opening another Live page or making a video',child.document.head.children.length===1 && opens===1 && !made.some(n=>n.tag==='video'));
        pop.close();
        ok('pop-out: restores the same canvas and view on close, exactly once',doc.body.children[0]===root && root.children[0]===canvas && child.closed && changes===2 && pop.win===null);
        pop.open(); child.closed=true; child.document=null; pop.close();
        ok('pop-out: an already-detached child document cannot strand the original canvas',doc.body.children[0]===root && root.children[0]===canvas && pop.win===null);
        const blocked=new LivePopout({open:()=>null},doc,root,{},()=>{});
        ok('pop-out: a blocked popup keeps the original view in place',!blocked.open() && doc.body.children[0]===root);
    }

    let p = page();
    await turn();
    const tiles = p.readers['/live/stream'], pen = () => p.readers['/live/pen'];
    const before = p.fetches.includes('/live/pen');
    tiles.push(hello(1));
    await turn();
    ok('page: the pen stream waits for the tile stream to say hello', !before && p.fetches.includes('/live/pen'));
    tiles.push(batch(0, 1));
    pen().push(hello(1)); pen().push(style); pen().push(sample(1, 20, 20));
    await turn(); p.paint();
    ok('page: starts with unavailable localStorage and paints fast ink', has(p.overlay, 'fill'));
    const tile = new Uint8Array(9), td = new DataView(tile.buffer);
    td.setUint16(4, 100, true); td.setUint16(6, 100, true);
    tiles.push(frame(2, tile)); tiles.push(batch(1, 1));
    pen().push(sample(2, 30, 16));
    await turn(); p.overlay.calls = []; p.paint();
    ok('page: pen paints while tile decoding is still pending', has(p.overlay, 'fill') && has(p.overlay, 'stroke'));
    p.decode({close() {}}); await turn(); p.overlay.calls = []; p.paint();
    ok('page: tile paint retires its dot but keeps the newer segment', !has(p.overlay, 'fill') && has(p.overlay, 'stroke'));
    // A page turned: the pen's hello of the new ink epoch first. Its ink waits for a picture of it.
    pen().push(hello(2)); pen().push(style); pen().push(sample(3, 50, 20, 2)); pen().push(sample(4, 60, 16, 2));
    await turn(); p.overlay.calls = []; p.paint();
    ok('page: a new ink epoch shows no ink over the old picture', !inks(p.overlay));
    tiles.push(batch(0, 2));
    await turn(); p.overlay.calls = []; p.paint();
    ok('page: then the picture in that epoch comes, and the ink with it', inks(p.overlay));
    // The other order: the picture's batch of the next epoch first. The old ink goes at once.
    tiles.push(batch(0, 3));
    await turn(); p.overlay.calls = []; p.paint();
    ok('page: a picture of a newer ink epoch takes the old ink away', !inks(p.overlay));
    pen().push(hello(3)); pen().push(style); pen().push(sample(5, 70, 20, 3));
    await turn(); p.overlay.calls = []; p.paint();
    ok('page: and the pen\'s hello of it brings the new ink', inks(p.overlay));
    // Asleep, as the pen stream says it: no ink, no pen; awake again, nothing comes back by itself.
    const asleep = frame(5, new Uint8Array([1, 0, 255]));
    pen().push(asleep);
    await turn(); p.overlay.calls = []; p.paint();
    ok('page: a state but awake on the pen stream takes the ink away', !inks(p.overlay));
    p.handlers.keydown({key: 'm'});
    ok('page: M turns Monitor mode on, and asks for full screen on that key press',
        p.toggles.some(t => t[0] === 'monitor' && t[1] === true) && p.fullscreen === 1);
    p.handlers.keydown({key: 'm'});
    ok('page: M again turns it off', p.toggles.filter(t => t[0] === 'monitor').pop()[1] === false);

    // Real readers and paints, with virtual time: old watermarks can be painted, queued, or
    // still decoding when the first new sample arrives. Exercise both sides of the u32 wrap.
    for (const minutes of [36, 40, 71, 72]) for (const order of ['painted', 'queued', 'decoding', 'reset', 'empty', 'hello', 'foreign', 'burst', 'reconnect', 'clock-paused']) {
        const q = page();
        await turn();
        const t = q.readers['/live/stream'];
        t.push(hello(1));
        await turn();
        let r = q.readers['/live/pen'];
        const old = 1000000, oldMs = 0xffff0000, gap = minutes * 60000;
        const id = (old + gap * 1000) >>> 0, ms = (oldMs + gap) >>> 0;
        t.push(batch(old, 1, oldMs));
        r.push(hello(1)); r.push(style); r.push(sample(old, 20, 20, 1, oldMs));
        await turn(); q.paint();
        if (order !== 'clock-paused') q.advance(gap);
        if (order === 'queued' || order === 'decoding') {
            if (order === 'decoding') t.push(frame(2, tile));
            t.push(batch(old, 1, oldMs));
            await turn();
        }
        if (order === 'reconnect') {
            r.end(); await turn();
            q.timers.shift().fn(); await turn();
            r = q.readers['/live/pen'];
            r.push(hello(1)); r.push(style);
        }
        if (order === 'hello') { r.push(hello(1)); r.push(style); }
        if (order === 'foreign') {
            r.push(sample(old, 80, 20, 2, oldMs, true));
            await turn();
        }
        if (order === 'empty') {
            const empty = new Uint8Array(8), d = new DataView(empty.buffer);
            d.setUint32(0, 1, true); d.setUint32(4, 1, true);
            r.push(frame(7, empty));
            await turn();
        }
        if (order === 'burst') {
            const body = new Uint8Array(48), d = new DataView(body.buffer);
            d.setUint32(0, 1, true);
            body.set(sample((old + 4000) >>> 0, 25, 16, 1, (oldMs + 4) >>> 0).subarray(13), 8);
            body.set(sample(id, 40, 20, 1, ms).subarray(13), 28);
            r.push(frame(7, body));
        } else r.push(sample(id, 40, 20, 1, ms, order === 'reset'));
        r.push(sample((id + 4000) >>> 0, 50, 16, 1, (ms + 4) >>> 0));
        await turn(); q.paint();
        const prefix = 'recovery: ' + minutes + ' minutes, ' + order;
        ok(prefix + ': fresh ink and dot paint immediately', has(q.overlay, 'fill') && has(q.overlay, 'stroke') &&
            shownCalls(q.canvases[4].ctx).some(c => c[0] === 'arc' && c[1] >= 50));
        if (order === 'decoding') { q.decode({close() {}}); await turn(); q.paint(); }
        // Repeated old ack from a layer batch must not retire new ink, even after decoding.
        t.push(batch(old, 1, oldMs));
        await turn(); q.paint();
        ok(prefix + ': stale tile acknowledgement keeps fresh ink', has(q.overlay, 'fill') && has(q.overlay, 'stroke'));
        t.push(batch(id, 1, ms));
        await turn(); q.paint();
        ok(prefix + ': current acknowledgement retires only its ink', !has(q.overlay, 'fill') && has(q.overlay, 'stroke'));
        t.push(batch((id + 4000) >>> 0, 1, (ms + 4) >>> 0));
        await turn(); q.paint();
        ok(prefix + ': next acknowledgement retires the rest', !inks(q.overlay));
    }

    // Tiles can already cover the first post-idle sample. Recovery must keep that valid ack,
    // while the dot still follows the pen and only the unacknowledged tail draws as quick ink.
    {
        const q = page(); await turn();
        const t = q.readers['/live/stream']; t.push(hello(1)); await turn();
        const r = q.readers['/live/pen'], gap = 40 * 60000, old = 1000000, id = (old + gap * 1000) >>> 0;
        t.push(batch(old, 1, 100)); r.push(hello(1)); r.push(style); r.push(sample(old, 20, 20));
        await turn(); q.paint(); q.advance(gap);
        t.push(batch(id, 1, gap + 100)); await turn(); q.paint();
        r.push(sample(id, 40, 20, 1, gap + 100)); r.push(sample(id + 4000, 50, 16, 1, gap + 104));
        await turn(); q.paint();
        ok('recovery: tiles first keep their valid ack and draw only the newer tail',
            !has(q.overlay, 'fill') && has(q.overlay, 'stroke') && has(q.canvases[4].ctx, 'arc'));
    }
    // The meter must count the first paint of an ack, not a repeated watermark's idle time.
    // After silence it discards previous observations and calibrates again, even if the local
    // clock barely advanced (the server's sample ms detects this kind of sleep).
    {
        let serverOffset = 0;
        const q = page((url, now) => url === '/live/time' ? {ok: true, json: async () => ({ms: (now + serverOffset) >>> 0})} : null);
        await turn();
        q.elements.find(e => e.textContent === 'latency').click(); await turn();
        const t = q.readers['/live/stream']; t.push(hello(1)); await turn();
        const r = q.readers['/live/pen']; r.push(hello(1)); r.push(style); r.push(sample(1000000, 20, 20, 1, 1000));
        t.push(batch(1000000, 1, 1000)); await turn(); q.paint();
        const meter = q.elements.find(e => e.tag === 'output');
        const tileAges = () => meter.textContent.split(' | ')[1];
        const first = tileAges();
        q.advance(5000); t.push(batch(1000000, 1, 1000)); await turn(); q.paint();
        ok('diagnostics: repeated tile watermark does not inflate paint latency', tileAges() === first);
        const syncs = q.fetches.filter(u => u === '/live/time').length;
        const gap = 40 * 60000, id = (1000000 + gap * 1000) >>> 0;
        serverOffset = 1000 + gap - q.now;
        r.push(sample(id, 40, 20, 1, 1000 + gap)); await turn(); q.paint();
        ok('diagnostics: recovery drops old tile ages and asks for a fresh clock calibration',
            tileAges() === 'tileAge: ...' && q.fetches.filter(u => u === '/live/time').length > syncs &&
            meter.textContent.startsWith('sampleAge: 100.0 / 100.0 / 100.0 ms'));
    }

    // The readout's clock (#635): over a link of 3 ms each way where each request connects first (12 ms), the ages are
    // read by the request's own times, which the browser's records give (at most 250 kept, as browsers do: more
    // are dropped until they are cleared; late: the record comes a task after the answer).
    {
        const link = async (record, {late = false, most = 250} = {}) => {
            let q = null, kept = [];
            const performance = {now: () => q ? q.now : 1000};
            if (record) Object.assign(performance, {getEntriesByType: () => kept.slice(), clearResourceTimings() { kept = []; }});
            const add = (url, e) => { if (kept.length < most) kept.push(Object.assign({name: 'http://10.0.0.5:8080' + url}, e)); };
            q = page(url => {
                if (!q || url === '/live/stream' || url === '/live/pen') return null;
                const at = q.now;
                if (url !== '/live/time') { add(url, {startTime: at, requestStart: at, responseStart: at}); return {ok: true, json: async () => ({})}; }
                q.advance(12); q.advance(3);
                const ms = q.now + 5000;
                q.advance(3);
                const own = {startTime: at, requestStart: at + 12, responseStart: at + 18}, put = () => { if (record) add(url, record(own)); };
                if (late) q.timers.push({fn: put, ms: 0, at: q.now}); else put();
                return {ok: true, json: async () => ({ms})};
            }, {globals: {performance}});
            await turn();
            const latency = q.elements.find(e => e.textContent === 'latency'), meter = q.elements.find(e => e.tag === 'output');
            const read = async () => {
                const t = q.readers['/live/stream'], r = q.readers['/live/pen'] || (t.push(hello(1)), await turn(), q.readers['/live/pen']);
                r.push(hello(1)); r.push(style);
                const ms = q.now + 5000;
                r.push(sample((ms * 1000) >>> 0, 20, 20, 1, ms)); await turn(); q.paint();
                const said = meter.textContent.split(' | ');
                return [said[0].match(/[\d.]+/)[0], said[said.length - 1].match(/[\d.]+/)[0]].join();
            };
            latency.click(); await q.run(30);
            return {q, read, kept: () => kept.length, add};
        };
        // (a sample painted 100 ms after the tablet read it; today's way gives 106 and 9: the connection halved)
        const own = await (await link(e => e)).read(), late = await (await link(e => e, {late: true})).read(), none = await (await link(null)).read();
        ok('latency: the clocks compared by the request\'s own times: a pen 100 ms old reads ' + own + ' (the uncertainty after it), also when the record comes a task late (' + late +
            '), and ' + none + ' in a browser that keeps none', own === '100.0,3.0' && late === own && none === '106.0,9.0');
        const bad = [];
        for (const f of [e => ({startTime: e.startTime}), e => ({...e, requestStart: 0, responseStart: 0}), e => ({...e, requestStart: e.responseStart, responseStart: e.requestStart})])
            bad.push(await (await link(f)).read());
        ok('latency: as before where a record\'s times are missing, zero or in the wrong order (' + bad.join(' ') + ')', bad.every(v => v === none));
        // An hour of it, and a thousand keys sent meanwhile: the records never fill up, and the times are still the request's own.
        const l = await link(e => e);
        let most = 0;
        for (let i = 0; i < 120; i++) {
            for (let k = 0; k < 9; k++) l.add('/live/key', {startTime: l.q.now, requestStart: l.q.now, responseStart: l.q.now});
            most = Math.max(most, l.kept());
            l.q.advance(30000); await l.q.run(3);
        }
        const asked = l.q.fetches.filter(u => u === '/live/time').length, after = await l.read();
        ok('latency: after an hour (' + asked + ' requests) the browser holds ' + most + ' records at most, and the ages are read as at the start (' + after + ')',
            asked > 900 && most < 20 && after === own);
        // Switched off and on while a round is under way: the newer round alone goes on, eight requests, and one timer for the next.
        const m = await link(e => e), latency = m.q.elements.find(e => e.textContent === 'latency');
        const n = m.q.fetches.length;
        latency.click(); latency.click(); latency.click(); latency.click(); await m.q.run(20);
        ok('latency: a round begun while another is under way takes over from it', m.q.fetches.length - n <= 10 && m.q.timers.filter(t => !t.ran && t.ms === 30000).length === 1 &&
            (await m.read()) === own);
    }

    // The pen stream on a Kindle without it (404, and Live view off): it waits for the next tile
    // hello, never polls; a failure backs off as the tile stream does, from 500 ms to 8 s.
    let answer = {ok: false, status: 404};
    p = page(url => url === '/live/pen' ? answer : null);
    await turn();
    p.readers['/live/stream'].push(hello(1));
    for (let i = 0; i < 5; i++) await turn();
    const asked = () => p.fetches.filter(u => u === '/live/pen').length;
    ok('page: a 404 for the pen stream stops it, with no timer', asked() === 1 && p.timers.length === 0);
    answer = {ok: false, status: 500};
    p.readers['/live/stream'].push(hello(1));
    for (let i = 0; i < 5; i++) await turn();
    const delays = [];
    for (let i = 0; i < 6; i++) {
        const t = p.timers.shift();
        if (!t) break;
        delays.push(t.ms);
        t.fn();
        for (let k = 0; k < 5; k++) await turn();
    }
    ok('page: the next tile hello starts it again; failures back off to 8 s (' + delays + ')', asked() === 8 &&
        delays.join() === '500,1000,2000,4000,8000,8000');

    // The layers (frame 9): the toolbar drawn over the page once its batch is painted, gone from the
    // picture when its switch is off (the page under it shows), back when on; the switches and the
    // dot's settings start from their defaults where the browser keeps nothing.
    p = page();
    await turn();
    const t2 = p.readers['/live/stream'];
    t2.push(hello(1));
    const layer = new Uint8Array(14), ld = new DataView(layer.buffer);
    layer[0] = 0; ld.setUint16(2, 10, true); ld.setUint16(4, 20, true); ld.setUint16(6, 30, true); ld.setUint16(8, 40, true);
    t2.push(frame(9, layer)); t2.push(batch(0, 1));
    const bmp = {close() {}, tag: 'toolbar'};
    p.decode(bmp);
    for (let i = 0; i < 5; i++) await turn();
    const drewLayer = () => p.raw.calls.some(c => c[0] === 'drawImage' && c[1] === bmp && c[6] === 10 && c[7] === 20);
    ok('layers: a batch is composed at the next animation frame, not as it is read', !drewLayer());
    p.paint();
    ok('layers: the toolbar\'s layer drawn over the page, at its place', drewLayer());
    const toolbar = p.elements.find(e => e.textContent === 'toolbar');
    const status = p.elements.find(e => e.textContent === 'statusCorner');
    ok('layers: two switches, both on by default without storage', !!toolbar && !!status &&
       toolbar['@aria-checked'] === 'true' && status['@aria-checked'] === 'true');
    p.raw.calls = [];
    toolbar.click(); p.paint();
    ok('layers: switched off, the page under the toolbar shows and the layer does not',
       toolbar['@aria-checked'] === 'false' && !drewLayer() && p.raw.calls.some(c => c[0] === 'drawImage' && c[1] !== bmp && c[6] === 10));
    p.raw.calls = [];
    toolbar.click(); p.paint();
    ok('layers: on again, the layer is back', drewLayer());
    const empty = new Uint8Array(10);
    t2.push(frame(9, empty)); t2.push(batch(0, 1));
    for (let i = 0; i < 5; i++) await turn();
    p.raw.calls = [];
    toolbar.click(); toolbar.click(); p.paint();
    ok('layers: one no longer on the screen draws nothing', !drewLayer());
    // The toast (layer 2; 2.0.0-beta.2): drawn over the toolbar where they meet, with no switch of its
    // own (the toolbar's switched off, the toast still shows); gone with w = 0; taken away by any state but
    // awake, the toolbar kept; and a layer id the page does not know (as the toast's is to an older page) is
    // left out, the stream going on.
    {
        const q = page();
        await turn();
        const t = q.readers['/live/stream'];
        t.push(hello(1));
        const lay = (id, x, y, w, h) => {
            const b = new Uint8Array(w ? 14 : 10), d = new DataView(b.buffer);
            b[0] = id; [x, y, w, h].forEach((v, k) => d.setUint16(2 + k * 2, v, true));
            return frame(9, b);
        };
        const tb = {close() {}};
        q.decode(tb);  // (every layer's picture is this one: they are told apart by where they are drawn)
        t.push(lay(0, 10, 20, 30, 40)); t.push(lay(2, 5, 30, 60, 10)); t.push(batch(0, 1));
        for (let i = 0; i < 5; i++) await turn();
        q.raw.calls = []; q.paint();
        const at = (x, y) => q.raw.calls.findIndex(c => c[0] === 'drawImage' && c[1] === tb && c[6] === x && c[7] === y);
        ok('toast: drawn after the toolbar over the page, so on top where they meet', at(10, 20) >= 0 && at(5, 30) > at(10, 20));
        const toolbar = q.elements.find(e => e.textContent === 'toolbar');
        ok('toast: no switch of its own', !q.elements.some(e => e.textContent === 'toast'));
        q.raw.calls = []; toolbar.click(); q.paint();  // (the toolbar's rect made again: the toast's part of it from 10, 30)
        ok('toast: the toolbar switched off, the toast still shows', at(10, 20) < 0 && at(10, 30) >= 0);
        toolbar.click(); q.paint();
        t.push(lay(2, 0, 0, 0, 0)); t.push(batch(0, 1));
        for (let i = 0; i < 5; i++) await turn();
        q.raw.calls = []; q.paint();
        ok('toast: gone with w = 0, its place made again from the page and the toolbar',
            at(5, 30) < 0 && at(10, 30) >= 0 && q.raw.calls.some(c => c[0] === 'drawImage' && c[1] !== tb && c[6] === 5 && c[7] === 30));
        t.push(lay(2, 5, 30, 60, 10)); t.push(batch(0, 1));
        for (let i = 0; i < 5; i++) await turn();
        q.paint();
        t.push(frame(5, new Uint8Array([1, 0, 255])));
        for (let i = 0; i < 5; i++) await turn();
        q.raw.calls = []; q.paint();
        ok('toast: a state but awake takes it away and keeps the toolbar', at(5, 30) < 0 && at(10, 30) >= 0);
        t.push(frame(5, new Uint8Array([0, 0, 255])));
        t.push(lay(3, 0, 0, 10, 10)); t.push(batch(0, 1));
        t.push(lay(2, 5, 30, 60, 10)); t.push(batch(0, 1));
        for (let i = 0; i < 5; i++) await turn();
        q.raw.calls = []; q.paint();
        ok('layers: an id the page does not know is left out, and the next batch draws as before',
            at(0, 0) < 0 && at(5, 30) >= 0);
    }
    const select = p.elements.find(e => e.tag === 'select'), picker = p.elements.find(e => e.type === 'color');
    ok('dot: the size small and the first color by default, settable without storage', select.value === 'small' &&
       picker.value === '#f03c28' && (select.value = 'large', select.change(), true) && select.value === 'large');

    // The size engine, in a 100 x 100 room (the stand-in viewport less the rail's gutter) with a
    // 100 x 100 screen at one device pixel to a CSS pixel.
    {
        const store = {'grimoire.live.size': '0.5'};
        const q = page(null, {storage: store});
        await turn(); q.readers['/live/stream'].push(hello(1)); await turn(); q.paint();
        ok('size: a remembered 50% shows the screen at 50 px, averaged into 50 x 50 pixels', q.view.style.width === '50px' &&
            q.view.width === 50 && q.view.ctx.calls.some(c => c[0] === 'putImageData'));
        q.handlers.keydown({key: '0'});
        ok('size: 0 fits the page to its room, and is remembered', q.view.style.width === '100px' && store['grimoire.live.size'] === 'fit');
        q.handlers.keydown({key: '='}); q.handlers.keydown({key: '+'});
        q.view.ctx.calls = []; q.paint();
        ok('size: = and + step up the presets; above actual size the canvas keeps the Kindle\'s pixels, enlarged pixelated',
            q.view.style.width === '200px' && q.view.width === 100 && q.view.classList.contains('up') && store['grimoire.live.size'] === '2');
        q.handlers.keydown({key: '-'});
        ok('size: - steps down', q.view.style.width === '150px' && store['grimoire.live.size'] === '1.5');
        const viewport = q.elements.find(e => e.className === 'viewport'), wheel = viewport.listeners.wheel[0], stage = q.elements.find(e => e.className === 'stage');
        let prevented = 0;
        wheel({ctrlKey: true, deltaY: -50, deltaMode: 0, clientX: 50, clientY: 50, preventDefault() { prevented++; }});
        wheel({ctrlKey: false, deltaY: -50, preventDefault() { prevented++; }});
        ok('size: Ctrl+wheel (a pinch) is taken from the browser\'s page zoom and previewed as a scale; a plain wheel scrolls',
            prevented === 1 && /^scale\(/.test(stage.style.transform) && store['grimoire.live.size'] === '1.5');
        q.timers.filter(t => t.ms === 150).pop().fn();
        ok('size: the gesture commits 150 ms after its last event: larger, exact, remembered', store['grimoire.live.size'] === '2' &&
            stage.style.transform === '' && q.view.style.width === '200px');
        q.handlers.keydown({key: 'm'});
        ok('size: Monitor mode fits the page (in all of the room: no padding, no rail gutter) without forgetting the size chosen',
            q.view.style.width === '132px' && store['grimoire.live.size'] === '2');
        q.handlers.keydown({key: 'm'});
        ok('size: and the size comes back after it', q.view.style.width === '200px');
    }
    {
        const q = page(url => url === '/live/keys' ? {ok: true, json: async () => [{code: 12, mods: 0, key: 'Minus', label: 'Undo', action: 'undo'}]} : null);
        await turn(); q.readers['/live/stream'].push(hello(1)); await turn(); await turn();
        q.handlers.keydown({key: '-', code: 'Minus', preventDefault() {}});
        await turn();
        ok('size: a key live-keys.ini binds goes to the Kindle, not to the size', q.fetches.includes('/live/key') && q.view.style.width === '100px');
    }
    // One compose an animation frame, of the batches' rects together; a resize that keeps the size
    // makes no canvas again, and a burst of them is one layout.
    {
        const q = page();
        await turn();
        const t = q.readers['/live/stream'];
        t.push(hello(1)); await turn(); q.paint();
        const tileAt = (x, y) => { const b = new Uint8Array(9), d = new DataView(b.buffer); d.setUint16(0, x, true); d.setUint16(2, y, true);
            d.setUint16(4, 10, true); d.setUint16(6, 10, true); return frame(2, b); };
        t.push(tileAt(0, 0)); t.push(batch(0, 1)); t.push(tileAt(50, 50)); t.push(batch(0, 1));
        q.decode({close() {}});
        for (let i = 0; i < 6; i++) await turn();
        const composes = () => q.raw.calls.filter(c => c[0] === 'drawImage' && c[1] === q.canvases[0]);
        ok('frames: batches read are not composed until the frame', composes().length === 0);
        q.paint();
        const c = composes();
        ok('frames: two batches before one frame are one compose, of both rects', c.length === 1 && c[0].slice(2, 6).join() === '0,0,60,60');
        const sized = q.view.sized;
        q.handlers.resize(); q.handlers.resize(); q.handlers.resize();
        ok('resize: a burst of resize events asks one frame', q.raf.length === 1);
        q.paint();
        ok('resize: a layout that keeps the size makes no canvas again (which clears it)', q.view.sized === sized);
        const viewport = q.elements.find(e => e.className === 'viewport');
        viewport.clientWidth = 142;
        q.handlers.resize(); q.handlers.resize();
        q.view.ctx.calls = []; q.raw.calls = []; q.paint();
        ok('resize: while it lasts the canvas keeps its pixels, which the browser scales to the new size: nothing drawn or read (#616)',
            q.view.width === 100 && q.view.style.width === '50px' && q.view.sized === sized && q.view.ctx.calls.length === 0 &&
            !q.raw.calls.some(c => c[0] === 'getImageData'));
        q.timers.filter(t => t.ms === 150).pop().fn(); q.paint();
        ok('resize: and 150 ms after the last, one new canvas, the exact picture in it', q.view.width === 50 &&
            q.view.sized === sized + 2 && q.view.ctx.calls.some(c => c[0] === 'putImageData'));
    }
    // The rail: its sheets, buttons that give focus back after a click, keys between its buttons,
    // and fading only when it could cover the page and nothing moves.
    {
        const q = page();
        await turn();
        q.readers['/live/stream'].push(hello(1)); q.readers['/live/stream'].push(batch(0, 1));
        await turn(); await turn(); q.paint();
        ok('rail: nothing fades, and no timer runs, at load', !q.toggles.some(t => t[0] === 'chrome-idle' && t[1]) && q.timers.length === 0 &&
            q.intervals.length === 1);
        const sizeButton = q.elements.find(e => e['@aria-controls'] === 'live-size'), sizeSheet = q.elements.find(e => e.id === 'live-size');
        const settings = q.elements.find(e => e['@aria-controls'] === 'live-settings'), settingsSheet = q.elements.find(e => e.id === 'live-settings');
        sizeButton.click({detail: 1});
        ok('rail: Size opens its sheet, keeping focus (it opens, it does not act)', !sizeSheet.hidden &&
            sizeButton['@aria-expanded'] === 'true' && !sizeButton.blurred);
        settings.click({detail: 1});
        ok('rail: one sheet at a time', sizeSheet.hidden && !settingsSheet.hidden && sizeButton['@aria-expanded'] === 'false');
        let prevented = false;
        q.host.listeners.keydown[0]({key: 'Escape', target: settings, preventDefault() { prevented = true; }});
        ok('rail: Escape closes it, focus back on its button, the key kept from the Kindle', settingsSheet.hidden &&
            settings['@aria-expanded'] === 'false' && q.focused === settings && prevented);
        sizeButton.click({detail: 1});
        q.handlers.keydown({key: 'Escape', target: q.body, preventDefault() {}});
        ok('rail: Escape closes it with the focus outside the controls too (a click gave it back)', sizeSheet.hidden &&
            sizeButton['@aria-expanded'] === 'false');
        const monitorButton = q.button('monitor');
        q.host.listeners.keydown[0]({key: 'ArrowDown', target: monitorButton, preventDefault() {}});
        ok('rail: Down moves to the next button', q.focused === q.button('full'));
        monitorButton.click({detail: 1});
        ok('rail: an action clicked with a pointer gives its focus back (no Space presses it again)', monitorButton.blurred === 1);
        monitorButton.click({detail: 0});
        ok('rail: one pressed from the keyboard keeps it', monitorButton.blurred === 1 && monitorButton['@aria-pressed'] === 'false');
        q.intervals[0].fn();
        ok('rail: at Fit it stays: it covers nothing', !q.toggles.some(t => t[0] === 'chrome-idle' && t[1]));
        q.handlers.keydown({key: 'm'});
        q.advance(3000); q.intervals[0].fn();
        ok('rail: in Monitor mode it fades after 2.5 s with nothing moving', q.toggles.filter(t => t[0] === 'chrome-idle').pop()[1] === true);
        q.handlers['document.pointermove']();
        ok('rail: a move brings it back at once', q.toggles.filter(t => t[0] === 'chrome-idle').pop()[1] === false);
    }
    // A held eraser renews its lease on a timer of its own, only while it is held.
    {
        const sent = [];
        const q = page((url, now, o) => {
            if (url === '/live/keys') return {ok: true, json: async () => [{code: 18, mods: 0, key: 'e', label: 'Eraser', action: 'hold-eraser'}]};
            if (url === '/live/key') { sent.push(o.headers['X-Grimoire-Key']); return {ok: true}; }
            return null;
        });
        await turn(); await turn();
        q.handlers.keydown({key: 'e', code: 'KeyE', preventDefault() {}});
        await turn();
        const renew = q.timers.filter(t => t.ms === 500);
        ok('keys: holding the eraser arms one 500 ms renewal', renew.length === 1 && sent.join('|') === '18,0,1');
        renew[0].fn(); await turn();
        ok('keys: which renews the lease and arms the next', sent.join('|') === '18,0,1|18,0,2' && q.timers.filter(t => t.ms === 500).length === 2);
        q.handlers.keyup({key: 'e', code: 'KeyE', preventDefault() {}}); await turn();
        q.timers.filter(t => t.ms === 500).pop().fn(); await turn();
        ok('keys: released, it renews no more', sent.join('|') === '18,0,1|18,0,2|18,0,0' && q.timers.filter(t => t.ms === 500).length === 2);
    }
    // Document Picture-in-Picture: the stage alone moves to its window, whose frames draw it; this
    // tab is asked for none, and gets the same picture back, drawn whole, when it closes.
    {
        const pipRaf = [];
        const pipBody = {className: '', style: {setProperty() {}}, classList: {toggle() {}}, append(n) { this.child = n; }};
        const pipWin = {document: {head: {append() {}}, body: pipBody, addEventListener() {}}, closed: false, innerWidth: 100, innerHeight: 100,
            devicePixelRatio: 1, listeners: {}, focus() {}, addEventListener(t, fn) { this.listeners[t] = fn; },
            requestAnimationFrame: fn => pipRaf.push(fn), close() { this.closed = true; }};
        let asked = null;
        const q = page(null, {window: {documentPictureInPicture: {requestWindow(o) { asked = o; return Promise.resolve(pipWin); }}, open() {}}});
        await turn();
        const t = q.readers['/live/stream'];
        t.push(hello(1)); await turn(); q.paint();
        const pip = q.button('pictureInPicture'), stage = q.elements.find(e => e.className === 'stage');
        ok('pip: where the browser has Document PiP the button says Picture in picture', !!pip && !pip.hidden);
        pip.click(); await turn();
        ok('pip: a window of the screen\'s shape, half the screen tall, takes the stage alone', asked && asked.width === asked.height &&
            pipBody.child === stage && / pip$/.test(pipBody.className) && pip['@aria-pressed'] === 'true');
        pipRaf.splice(0).forEach(fn => fn());
        t.push(batch(0, 1)); await turn(); await turn();
        ok('pip: frames come from the PiP window only: this tab is asked for none', q.raf.length === 0 && pipRaf.length === 1);
        pipRaf.splice(0).forEach(fn => fn());
        q.view.ctx.calls = [];
        pipWin.listeners.pagehide();
        q.paint();
        ok('pip: closed, the same picture comes back, drawn whole', pipWin.closed && pip['@aria-pressed'] === 'false' &&
            q.view.ctx.calls.some(whole));
    }
    // Video picture in picture (no Document PiP): its own canvas's video, a frame only when the
    // picture changed, drawn by animation frames or (a hidden tab) the ticker; the page's view and
    // its quick ink draw nothing meanwhile, and the view is drawn whole when it ends.
    {
        const track = {frames: 0, requestFrame() { this.frames++; }};
        let fps = null;
        const vwin = {width: 80, height: 80, addEventListener() {}};
        const q = page(null, {
            window: {HTMLCanvasElement: {prototype: {captureStream() {}}}, HTMLVideoElement: {prototype: {requestPictureInPicture() {}}}},
            document: {pictureInPictureEnabled: true, pictureInPictureElement: null},
            canvas: {captureStream(f) { fps = f; return {getVideoTracks: () => [track]}; }},
            video: {play: () => Promise.resolve(), requestPictureInPicture: () => Promise.resolve(vwin)}});
        await turn();
        const t = q.readers['/live/stream'];
        t.push(hello(1)); await turn(); q.paint();
        const video = q.elements.find(e => e.tag === 'video'), pip = q.button('pictureInPicture');
        ok('pip (video): made at the first hello: a video of a canvas that makes frames only when asked', video && fps === 0 &&
            track.frames === 1 && !!pip && !pip.hidden);
        pip.click(); await turn(); q.paint();
        const out = q.canvases.find(c => c.width === 80 && c.ctx.calls.some(x => x[0] === 'drawImage'));
        ok('pip (video): floating, it is as big as its window\'s pixels', pip['@aria-pressed'] === 'true' && !!out && out.height === 80);
        const frames = track.frames, viewCalls = q.view.ctx.calls.length, inkCalls = q.overlay.calls.length;
        q.paint(); q.paint();
        ok('pip (video): no frame while nothing changes', track.frames === frames);
        t.push(frame(2, tile)); t.push(batch(0, 1)); q.decode({close() {}});
        for (let i = 0; i < 6; i++) await turn();
        const ticks = q.timers.filter(x => x.ms === 34);
        ok('pip (video): with the tab shown, the ticker only stands in for animation frames (34 ms, never 16)',
            ticks.length > 0 && !q.timers.some(x => x.ms === 16));
        q.advance(40);  // (no animation frame came)
        (ticks.pop() || {fn() {}}).fn();
        ok('pip (video): a change is one frame, from the ticker as well (a frame that does not come)', track.frames === frames + 1);
        q.paint();
        ok('pip (video): meanwhile the page\'s view and its quick ink draw nothing', track.frames === frames + 1 &&
            q.view.ctx.calls.length === viewCalls && q.overlay.calls.length === inkCalls);
        t.push(frame(2, tile)); t.push(batch(0, 1)); q.decode({close() {}});
        for (let i = 0; i < 6; i++) await turn();
        q.paint();
        const painted = track.frames;
        t.push(frame(2, tile)); t.push(batch(0, 1)); q.decode({close() {}});
        for (let i = 0; i < 6; i++) await turn();
        q.timers.filter(x => x.ms === 34).forEach(x => x.fn());
        const early = track.frames;
        q.paint();
        ok('pip (video): an animation frame just came, the ticker draws nothing: the next one draws it (one frame, as on the page)',
            painted > frames + 1 && early === painted && track.frames === painted + 1);
        video.leavepictureinpicture();
        q.paint();
        ok('pip (video): ended, the view is drawn whole again', pip['@aria-pressed'] === 'false' &&
            q.view.ctx.calls.slice(viewCalls).some(whole));
    }
    // Video PiP with this tab hidden (behind the floating window): no animation frames, and Firefox
    // Nightly 161 slows every timer of a hidden tab, a Worker's too, to once a second. A batch or a
    // pen packet is a frame as soon as it is read, with no timer or animation frame run; all the ink
    // that came is drawn, the dot at the newest sample; and a frame never asks for the next itself.
    {
        const track = {frames: 0, requestFrame() { this.frames++; }};
        const vwin = {width: 80, height: 80, addEventListener() {}};
        let out = null;  // (the canvas the video is of)
        const q = page(null, {
            window: {HTMLCanvasElement: {prototype: {captureStream() {}}}, HTMLVideoElement: {prototype: {requestPictureInPicture() {}}}},
            document: {pictureInPictureEnabled: true, pictureInPictureElement: null, hidden: true},
            canvas: {captureStream() { out = this; return {getVideoTracks: () => [track]}; }},
            video: {play: () => Promise.resolve(), requestPictureInPicture: () => Promise.resolve(vwin)}});
        await turn();
        const t = q.readers['/live/stream'];
        t.push(hello(1)); await turn(); q.paint();
        q.button('pictureInPicture').click(); await turn();
        for (let i = 0; i < 6; i++) await turn();
        q.raf.length = 0;
        const timersRun = q.timers.length, frames = track.frames;
        t.push(frame(2, tile)); t.push(batch(0, 1)); q.decode({close() {}});
        for (let i = 0; i < 6; i++) await turn();
        ok('pip (video, hidden tab): a batch is a frame as soon as it is read, no timer or animation frame run',
            !!out && out.width === 80 && track.frames === frames + 1);
        const pen = q.readers['/live/pen'];
        pen.push(hello(1)); pen.push(style); pen.push(sample(1, 20, 20));
        for (let i = 0; i < 6; i++) await turn();
        q.advance(10);
        out.ctx.calls = [];
        pen.push(sample(2, 30, 16, 1, 110));
        for (let i = 0; i < 6; i++) await turn();
        const calls = out.ctx.calls, mark = (30 + 0.5) * 0.8;
        ok('pip (video, hidden tab): a pen packet is a frame at once, all its ink drawn, the dot at its newest sample',
            track.frames > frames + 1 && calls.some(c => c[0] === 'lineTo' && c[1] === 30) &&
            calls.some(c => c[0] === 'arc' && Math.abs(c[1] - mark) < 1e-9));
        const fills = calls.filter(c => c[0] === 'fillRect');
        ok('pip (video, hidden tab): only what changed is drawn again: the pen\'s frame, a small box of the picture',
            fills.length > 0 && fills.every(c => c[3] * c[4] < 80 * 80 / 4) &&
            calls.some(c => c[0] === 'drawImage' && c.length === 10 && c[3] * c[4] < 80 * 80 / 4));
        const settled = track.frames;
        for (let i = 0; i < 6; i++) await turn();
        ok('pip (video, hidden tab): nothing new, no frame (a frame never asks for the next)',
            track.frames === settled && q.timers.length >= timersRun);
        q.advance(2);
        pen.push(sample(3, 35, 16, 1, 112));
        for (let i = 0; i < 6; i++) await turn();
        const early = track.frames;
        q.advance(8);
        out.ctx.calls = [];
        pen.push(sample(4, 40, 16, 1, 120));
        for (let i = 0; i < 6; i++) await turn();
        ok('pip (video, hidden tab): the pen moving on draws once 8 ms at most, the next packet drawing what waited',
            early === settled && track.frames === settled + 1 && out.ctx.calls.some(c => c[0] === 'lineTo' && c[1] === 40) &&
            out.ctx.calls.some(c => c[0] === 'lineTo' && c[1] === 35));
        q.advance(1);
        const lifted = track.frames;
        const lift = sample(5, 40, 0, 1, 121);
        lift[5 + 24] = 1;  // (hovering)
        pen.push(lift);
        for (let i = 0; i < 6; i++) await turn();
        ok('pip (video, hidden tab): a change of state (a lift) is drawn at once, however soon', track.frames === lifted + 1);
    }
    // Firefox 159 on: the video PiP API, but requestFrame on the capture stream, not its track
    // (measured on 159 and 161). Frames must still come only when asked, from the stream; and when
    // Firefox refuses to float the video, it goes in the page for Firefox's own button.
    for (const refuse of [false, true]) {
        const stream = {frames: 0, requestFrame() { this.frames++; }, getVideoTracks: () => [track]};
        const track = {};
        let fps = null;
        const vwin = {width: 80, height: 80, addEventListener() {}};
        const q = page(null, {
            window: {HTMLCanvasElement: {prototype: {captureStream() {}}}, HTMLVideoElement: {prototype: {requestPictureInPicture() {}}},
                navigator: {userAgent: 'Mozilla/5.0 (Macintosh) Gecko/20100101 Firefox/161.0'}},
            document: {pictureInPictureEnabled: true, pictureInPictureElement: null},
            canvas: {captureStream(f) { fps = f; return stream; }},
            video: {play: () => Promise.resolve(),
                requestPictureInPicture: () => refuse ? Promise.reject(Object.assign(new Error('no'), {name: 'NotSupportedError'})) : Promise.resolve(vwin)}});
        await turn();
        const t = q.readers['/live/stream'];
        t.push(hello(1)); await turn(); q.paint();
        const video = q.elements.find(e => e.tag === 'video'), pip = q.button('pictureInPicture');
        pip.click(); await turn(); await turn(); q.paint();
        if (!refuse) {
            const frames = stream.frames;
            t.push(frame(2, tile)); t.push(batch(0, 1)); q.decode({close() {}});
            for (let i = 0; i < 6; i++) await turn();
            q.advance(40);  // (no animation frame came)
            (q.timers.filter(x => x.ms === 34).pop() || {fn() {}}).fn();
            ok('pip (Firefox): frames asked of the capture stream, one per change', fps === 0 && frames >= 1 &&
                stream.frames === frames + 1 && pip['@aria-pressed'] === 'true');
            video.leavepictureinpicture();
        } else {
            ok('pip (Firefox): refused, the video goes in the page for Firefox\'s own button',
                pip['@aria-pressed'] === 'true' && video.classList.contains('shown'));
        }
    }
    {
        const q = page(null, {window: {open() {}}});
        await turn();
        ok('pip: without picture in picture, the button pops the picture out', !!q.button('pip') && !q.button('pictureInPicture'));
    }
    // View settings' sliders, on a Grimoire that keeps no look (no /live/look: this browser's
    // localStorage keeps it, as before #604). A drag's steps draw the picture once a frame; a state
    // frame while one is held never moves its thumb or the picture; let go (with no change event, as
    // Chrome sends none for a drag that ends where the last one did) the level chosen stays, the
    // front light's own level too, and is kept. Brightness dims the light, warm or not, inverted or
    // on transparent paper, is kept, and "As on the Kindle" takes warmth back to the front light's,
    // kept as follow, and leaves brightness be.
    const {pictureLight} = require('../web/live.js');
    const lit = (warm, b, a = 255) => pictureLight(warm, b).concat(a).join();
    // (a page whose Kindle's pixels are paper at the first, ink at the second, paper after; what it
    // last drew, and its sliders)
    function lookPage(respond, store) {
        const q = page(respond, store ? {storage: store} : {});
        q.raw.getImageData = (x, y, w, h) => {
            const data = new Uint8ClampedArray(w * h * 4).fill(255);
            data[4] = data[5] = data[6] = 0;
            return {data};
        };
        const viewCtx = q.view.ctx;  // (the view at the screen's size: one of its pixels each)
        q.draws = () => viewCtx.calls.filter(c => c[0] === 'putImageData').length;
        q.px = i => {  // (pixel i of the picture as last drawn: r,g,b,a)
            const c = viewCtx.calls.filter(c => c[0] === 'putImageData').pop();
            return Array.from(c[1].data.slice(i * 4, i * 4 + 4)).join();
        };
        const range = max => q.elements.find(e => e.tag === 'input' && e.type === 'range' && e.max === max);
        q.warmth = range('24'); q.bright = range('100');
        q.keepTimers = () => q.timers.filter(x => x.ms === 400);
        return q;
    }
    {
        const store = {'grimoire.live.brightness': '60', 'grimoire.live.warmth': 'follow'};
        const posts = [];
        const q = lookPage((url, now, o) => { if (o && o.method === 'POST') posts.push(url); return null; }, store);
        const {draws, px, warmth, bright} = q;
        await turn();
        const t = q.readers['/live/stream'];
        t.push(hello(1)); t.push(frame(5, new Uint8Array([0, 0, 8]))); await turn(); q.paint();
        ok('sliders: warmth shows the Kindle\'s (kept as follow), brightness the one kept, its percent said', warmth.value === '8' &&
            bright.value === '60' && bright['@aria-valuetext'] === '60%' && q.button('follow').hidden === true);
        ok('sliders: the picture is in the Kindle\'s warmth at the kept brightness, ink black', px(0) === lit(8, 60) &&
            px(1) === '0,0,0,255');
        warmth.listeners.pointerdown[0]({});
        const before = draws();
        for (const v of ['7', '5', '3']) { warmth.value = v; warmth.input(); }
        ok('sliders: a drag\'s steps only ask for a frame', draws() === before && q.raf.length > 0);
        q.paint();
        ok('sliders: the frame draws the picture once, at the step reached', draws() === before + 1 && px(0) === lit(3, 60) &&
            warmth.value === '3');
        warmth.value = '8'; warmth.input(); q.paint();  // (back on the Kindle's, still held)
        t.push(frame(5, new Uint8Array([0, 0, 20]))); await turn(); q.paint();
        ok('sliders: the Kindle\'s warmth changing mid-drag, even dragged onto it, moves neither the thumb nor the picture',
            warmth.value === '8' && px(0) === lit(8, 60));
        warmth.value = '20'; warmth.input(); q.paint();
        q.handlers['document.pointerup']({});
        q.paint();
        t.push(frame(5, new Uint8Array([0, 0, 22]))); await turn(); q.paint();
        ok('sliders: let go on the Kindle\'s own warmth, the level chosen stays, kept as a level, not followed',
            warmth.value === '20' && px(0) === lit(20, 60) && q.button('follow').hidden === false &&
            store['grimoire.live.warmth'] === '20');
        bright.listeners.pointerdown[0]({});
        bright.value = '35'; bright.input(); q.paint();
        ok('sliders: a brightness step is not kept yet', store['grimoire.live.brightness'] === '60');
        bright.change();
        ok('sliders: brightness is the picture\'s at the next frame, and kept once let go', store['grimoire.live.brightness'] === '35' &&
            px(0) === lit(20, 35) && px(1) === '0,0,0,255' && bright['@aria-valuetext'] === '35%');
        const invert = q.button('invert');
        invert.click(); q.paint();
        ok('sliders: inverted, the paper is black and the ink in the dimmed warm light', px(0) === '0,0,0,255' && px(1) === lit(20, 35));
        q.button('clear').click(); q.paint();
        ok('sliders: on transparent paper too, inverted: the ink in the dimmed light, the paper clear', px(0).endsWith(',0') &&
            px(1) === lit(20, 35));
        invert.click(); q.paint();
        ok('sliders: transparent paper, not inverted: black ink, no light to dim', px(0).endsWith(',0') && px(1) === '0,0,0,255');
        q.button('clear').click();
        warmth.listeners.pointerdown[0]({}); warmth.value = '2'; warmth.input(); warmth.change(); q.paint();
        q.button('follow').click(); q.paint();
        ok('sliders: As on the Kindle takes warmth back to the Kindle\'s, kept as follow, and leaves brightness be',
            warmth.value === '22' && bright.value === '35' && px(0) === lit(22, 35) && store['grimoire.live.warmth'] === 'follow' &&
            q.button('follow').hidden === true);
        ok('sliders: a Grimoire without /live/look is sent no look', posts.length === 0 && q.keepTimers().length === 0);
    }
    // Nothing kept, in this browser or on the Kindle: warmth halfway and 90% brightness, whatever the
    // front light's (#604, the owner: "change the default to 90 Brightness and warmth at halfway"),
    // with "As on the Kindle" there to follow it. The same where the browser keeps nothing at all.
    for (const store of [{}, null]) {
        const q = lookPage(null, store);
        await turn();
        q.readers['/live/stream'].push(hello(1)); q.readers['/live/stream'].push(frame(5, new Uint8Array([0, 0, 8])));
        await turn(); q.paint();
        ok('look: nothing kept' + (store ? '' : ' (no storage)') + ', warmth halfway and brightness 90%, As on the Kindle offered',
            q.warmth.value === '12' && q.bright.value === '90' && q.px(0) === lit(12, 90) && q.button('follow').hidden === false);
    }
    // The look the Kindle keeps (#604): GET /live/look at each connection gives it, over this
    // browser's own. A drag sends nothing at its steps; let go, once the choice has rested, one POST
    // (X-Grimoire-Look) of what changed; a run of key presses one too; "As on the Kindle" is kept as
    // follow. A reconnection takes the newest any viewer chose, but for what this page chose and
    // the Kindle did not take, which it sends then.
    {
        let kept = {warmth: 5, brightness: 70}, refuse = false;
        const posts = [];
        const store = {'grimoire.live.brightness': '40', 'grimoire.live.warmth': '20'};
        const q = lookPage((url, now, o) => {
            if (url !== '/live/look') return null;
            if (o && o.method === 'POST') {
                posts.push(o.headers['X-Grimoire-Look']);
                return refuse ? {ok: false, status: 503} : {ok: true};
            }
            return {ok: true, json: async () => kept};
        }, store);
        const {px, warmth, bright} = q;
        await turn();
        let t = q.readers['/live/stream'];
        t.push(hello(1)); t.push(frame(5, new Uint8Array([0, 0, 8]))); await turn(); q.paint();
        ok('look: the Kindle\'s kept look at the connection, over this browser\'s', q.fetches.includes('/live/look') &&
            warmth.value === '5' && bright.value === '70' && px(0) === lit(5, 70) && q.button('follow').hidden === false);
        bright.listeners.pointerdown[0]({});
        for (const v of ['65', '60', '55']) { bright.value = v; bright.input(); }
        q.paint();
        ok('look: a drag\'s steps send nothing', posts.length === 0 && q.keepTimers().length === 0 && px(0) === lit(5, 55));
        q.handlers['document.pointerup']({}); bright.change();
        ok('look: let go, kept in this browser at once, sent to the Kindle once it rests',
            store['grimoire.live.brightness'] === '55' && posts.length === 0 && q.keepTimers().length > 0);
        q.keepTimers().pop().fn(); await turn();
        ok('look: one POST, of the brightness alone', posts.join('|') === 'brightness=55');
        for (const v of ['6', '7', '8']) { warmth.value = v; warmth.input(); warmth.change(); }
        q.paint();
        q.keepTimers().pop().fn(); await turn();
        ok('look: a run of key presses sends one POST, the warmth alone (the front light\'s level, kept as a level)',
            posts.join('|') === 'brightness=55|warmth=8' && warmth.value === '8' && q.button('follow').hidden === false);
        for (const x of q.keepTimers()) x.fn();
        await turn();
        ok('look: nothing sent twice', posts.length === 2);
        q.button('follow').click(); q.paint();
        q.keepTimers().pop().fn(); await turn();
        ok('look: As on the Kindle is kept as follow', posts[2] === 'warmth=follow' && store['grimoire.live.warmth'] === 'follow' &&
            warmth.value === '8' && q.button('follow').hidden === true);
        // Another viewer chooses meanwhile; this page's next brightness is not taken (the Kindle asleep).
        kept = {warmth: 3, brightness: 30};
        refuse = true;
        bright.listeners.pointerdown[0]({}); bright.value = '35'; bright.input(); q.handlers['document.pointerup']({});
        q.keepTimers().pop().fn(); await turn();
        ok('look: a choice the Kindle does not take', posts[3] === 'brightness=35');
        refuse = false;
        t.end();
        for (let i = 0; i < 3; i++) await turn();
        q.timers.filter(x => x.ms === 500).pop().fn();
        for (let i = 0; i < 3; i++) await turn();
        t = q.readers['/live/stream'];
        t.push(hello(2)); t.push(frame(5, new Uint8Array([0, 0, 8]))); await turn(); q.paint();
        ok('look: a reconnection takes the newest kept warmth, and sends the brightness the Kindle did not take',
            warmth.value === '3' && bright.value === '35' && px(0) === lit(3, 35) && posts[4] === 'brightness=35' &&
            posts.length === 5 && q.button('follow').hidden === false);
    }
    // #616: the look laid on at the picture's own size, after the mean, gives the pixels the look
    // laid on the screen's every pixel before it gave (oldRepaint, kept above), within 1 of 255 a
    // channel: on a screen of thin ruling, dither, a ramp and gray ink, in every look the page has,
    // at the sizes the view, video PiP and Actual size take; quick ink laid over either the same, and
    // video PiP's picture over its fill. A recording's picture (the screen's own pixels, by the
    // table) is the old loop's to the bit.
    {
        const W = 397, H = 531, src = screenOf(W, H);
        const looks = {'plain': {invert: false, clear: false, light: [255, 255, 255]},
            'inverted': {invert: true, clear: false, light: [255, 255, 255]},
            'a warm light': {invert: false, clear: false, light: pictureLight(24, 100)},
            'a dim light': {invert: false, clear: false, light: pictureLight(0, 10)},
            'halfway warm at 90%': {invert: false, clear: false, light: pictureLight(12, 90)},
            'inverted in a warm dim light': {invert: true, clear: false, light: pictureLight(20, 35)},
            'transparent paper': {invert: false, clear: true, light: pictureLight(12, 90)},
            'transparent paper, inverted': {invert: true, clear: true, light: pictureLight(24, 60)}};
        for (const [name, look] of Object.entries(looks)) {
            const shown = oldRepaint(src, look), fill = (look.invert ? [0, 0, 0] : look.light).concat(255);
            let w = 0, wi = 0, wv = 0;
            for (const [dw, dh] of [[131, 175], [224, 300], [112, 150], [W, H]]) {
                const was = oldShow(shown, W, H, dw, dh), now = newShow(src, W, H, dw, dh, look);
                w = Math.max(w, worst(was, now));
                for (const tool of [0, 3, 4]) for (const opacity of [0.35, 1]) {  // (the pen, white ink, the highlighter)
                    const [r, g, b, a] = shade(tool === 3 ? 255 : INK_LEVEL[tool], look);
                    wi = Math.max(wi, worstOver(was, now, [r, g, b, opacity * a]));
                }
                wv = Math.max(wv, worstOver(was, now, null, fill));
            }
            ok('look (#616), ' + name + ': the pixels laid on after the mean are the old ones within 1 at every size (' + w +
               '), with quick ink over them (' + wi + ') and in video PiP over its fill (' + wv + ')', w <= 1 && wi <= 1 && wv <= 1);
        }
        let differ = 0;
        for (const look of Object.values(looks)) {
            const table = lookTable(look), px = new Uint32Array(W * H), was = oldRepaint(src, look);
            for (let i = 0; i < W * H; i++) px[i] = table[src[i * 4]];
            const now = new Uint8ClampedArray(px.buffer);
            for (let i = 0; i < now.length; i++) if (now[i] !== was[i]) differ++;
        }
        ok('look (#616): a recording\'s picture, the screen\'s own pixels by the table, is the old loop\'s to the bit, in every look', differ === 0);
        // A changed rect's levels are the whole picture's, read a band at a time.
        let seed = 5, mismatched = 0, largest = 0;
        const rnd = () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
        for (const [dw, dh] of [[131, 175], [W, H], [200, 90]]) {
            const all = new Uint8ClampedArray(dw * dh);
            grayAverage(rectOf(src, W), W, H, dw, dh, {x: 0, y: 0, w: W, h: H}, all);
            for (let k = 0; k < 40; k++) {
                const x = Math.floor(rnd() * W), y = Math.floor(rnd() * H);
                const d = {x, y, w: 1 + Math.floor(rnd() * (W - x)), h: 1 + Math.floor(rnd() * (H - y))};
                const part = new Uint8ClampedArray(dw * dh), rows = [];
                const r = grayAverage((rx, ry, rw, rh) => { rows.push(rh); return rectOf(src, W)(rx, ry, rw, rh); }, W, H, dw, dh, d, part);
                largest = Math.max(largest, ...rows);
                for (let yy = r.y; yy < r.y + r.h; yy++) for (let xx = r.x; xx < r.x + r.w; xx++)
                    if (part[yy * dw + xx] !== all[yy * dw + xx]) mismatched++;
            }
        }
        ok('look (#616): a changed rect\'s levels are the whole picture\'s, read ' + BAND + ' rows at most at a time',
           mismatched === 0 && largest <= BAND);
    }
    // The page itself (#616): its view at Fit (224 x 300 of a 397 x 531 screen) and at Actual size,
    // and a recording's picture, against the reference, in each look its controls give. A slider
    // step reads none of the screen's pixels and draws the view once, at its size; a recording's
    // picture waits while the slider is held and catches up once, when it is let go.
    {
        const W = 397, H = 531, src = screenOf(W, H), read = rectOf(src, W);
        const store = {'grimoire.live.warmth': '0', 'grimoire.live.brightness': '100'};
        let rec = null;
        class Recorder {
            static isTypeSupported(t) { return /^video\/mp4/.test(t); }
            constructor() { rec = this; }
            start() {}
            stop() { try { this.onstop(); } catch (e) { /* (saving the file: no stand-in for it) */ } }
        }
        const q = page(null, {pixels: true, storage: store, globals: {MediaRecorder: Recorder}, window: {MediaRecorder: Recorder},
            canvas: {captureStream: () => ({getVideoTracks: () => [{}]})}});
        q.raw.getImageData = (x, y, w, h) => { q.raw.calls.push(['getImageData', x, y, w, h]); return {width: w, height: h, data: read(x, y, w, h)}; };
        const vp = q.elements.find(e => e.className === 'viewport');
        vp.clientWidth = 392;
        vp.clientHeight = 332;
        await turn();
        const t = q.readers['/live/stream'];
        t.push(helloOf(W, H)); t.push(frame(5, new Uint8Array([0, 0, 255]))); await turn(); q.paint();
        const reads = () => q.raw.calls.filter(c => c[0] === 'getImageData').length;
        const puts = () => q.view.ctx.calls.filter(c => c[0] === 'putImageData').length;
        const range = max => q.elements.find(e => e.tag === 'input' && e.type === 'range' && e.max === max);
        const warmth = range('24'), bright = range('100');
        const lookNow = (invert, clear, warm, b) => ({invert, clear, light: pictureLight(warm, b)});
        const same = (look, dw = 224, dh = 300) => worst(oldShow(oldRepaint(src, look), W, H, dw, dh), q.view.ctx.px);
        ok('page (#616): the view at Fit is 224 x 300, in the plain look, the old pixels within 1 (' + same(lookNow(false, false, 0, 100)) + ')',
           q.view.width === 224 && q.view.height === 300 && same(lookNow(false, false, 0, 100)) <= 1);
        // A drag's steps, warmth then brightness: each frame one draw of the view, no read.
        let r0 = reads(), p0 = puts(), steps = [];
        warmth.listeners.pointerdown[0]({});
        for (const v of ['8', '16', '24']) { warmth.value = v; warmth.input(); q.paint(); steps.push(same(lookNow(false, false, Number(v), 100))); }
        q.handlers['document.pointerup']({});
        q.paint();
        bright.listeners.pointerdown[0]({});
        for (const v of ['50', '10']) { bright.value = v; bright.input(); q.paint(); steps.push(same(lookNow(false, false, 24, Number(v)))); }
        q.handlers['document.pointerup']({});
        q.paint();
        ok('page (#616): five slider steps, a warm light to a dim one: no read of the screen, one draw of the view each, the old pixels within 1 (' +
           steps + ')', reads() === r0 && puts() === p0 + 5 && steps.every(x => x <= 1));
        const invert = q.button('invert'), clear = q.button('clear');
        const checks = [];
        r0 = reads();
        invert.click(); q.paint(); checks.push(same(lookNow(true, false, 24, 10)));
        clear.click(); q.paint(); checks.push(same(lookNow(true, true, 24, 10)));
        invert.click(); q.paint(); checks.push(same(lookNow(false, true, 24, 10)));
        clear.click(); q.paint(); checks.push(same(lookNow(false, false, 24, 10)));
        ok('page (#616): inverted, transparent paper (inverted and not) and back: no read, the old pixels within 1 (' + checks + ')',
           reads() === r0 && checks.every(x => x <= 1));
        // A page turn reads the screen once, a band at a time; a tile's change reads what it reaches.
        q.decode({close() {}});
        r0 = reads();
        t.push(tileOf(0, 0, W, H)); t.push(batch(0, 1)); for (let i = 0; i < 4; i++) await turn(); q.paint();
        const turned = q.raw.calls.filter(c => c[0] === 'getImageData').slice(r0);
        ok('page (#616): a page turn reads the screen once, ' + BAND + ' rows at most a read (' + turned.length + ' reads)',
           turned.reduce((n, c) => n + c[3] * c[4], 0) === W * H && turned.every(c => c[4] <= BAND) && same(lookNow(false, false, 24, 10)) <= 1);
        // Actual size: the view at the screen's own pixels, a look step still no read.
        q.elements.find(e => e.tag === 'button' && e.title === 'actual').click(); q.paint();
        r0 = reads();
        warmth.listeners.pointerdown[0]({}); warmth.value = '12'; warmth.input(); q.paint();
        q.handlers['document.pointerup']({}); q.paint();
        ok('page (#616): at Actual size a step reads nothing either, the old pixels within 1 (' + same(lookNow(false, false, 12, 10), W, H) + ')',
           q.view.width === W && reads() === r0 && same(lookNow(false, false, 12, 10), W, H) <= 1);
        // Recording: shown made (the screen's own size), in the look; held, it waits; let go, once.
        const shown = q.canvases[2], record = q.elements.find(e => e.className === 'ic ic-rec');
        ok('page (#616): no recording, no picture of the screen\'s size in the look (shown is 0 x 0)', shown.width === 0);
        r0 = reads();
        record.click();
        const exact = look => { const a = oldRepaint(src, look), b = shown.ctx.px; let n = 0; for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) n++; return n; };
        ok('page (#616): Record makes shown, once, the old loop\'s pixels to the bit', !!rec && shown.width === W && reads() === r0 + 1 &&
           exact(lookNow(false, false, 12, 10)) === 0);
        const shownPuts = () => shown.ctx.calls.filter(c => c[0] === 'putImageData').length, s0 = shownPuts();
        r0 = reads();
        bright.listeners.pointerdown[0]({});
        for (const v of ['30', '60', '95']) { bright.value = v; bright.input(); q.paint(); }
        ok('page (#616): recording, a drag\'s steps leave shown as it was: no read, no draw', reads() === r0 && shownPuts() === s0);
        q.handlers['document.pointerup']({}); q.paint();
        ok('page (#616): let go, shown catches up once, in the look reached, to the bit', reads() === r0 + 1 && shownPuts() === s0 + 1 &&
           exact(lookNow(false, false, 12, 95)) === 0);
        record.click();
        ok('page (#616): the recording stopped, shown and film are given back (0 x 0)', shown.width === 0 && q.canvases[6].width === 0);
    }
    // Video PiP's picture (#616): averaged from the screen once when it floats, then, in a look step,
    // laid in the new look with no read; the old pixels within 1 (112 x 150 in a 150 x 150 window).
    {
        const W = 397, H = 531, src = screenOf(W, H), read = rectOf(src, W);
        const track = {frames: 0, requestFrame() { this.frames++; }};
        const vwin = {width: 150, height: 150, addEventListener() {}};
        const q = page(null, {pixels: true, storage: {'grimoire.live.warmth': '6', 'grimoire.live.brightness': '80'},
            window: {HTMLCanvasElement: {prototype: {captureStream() {}}}, HTMLVideoElement: {prototype: {requestPictureInPicture() {}}}},
            document: {pictureInPictureEnabled: true, pictureInPictureElement: null},
            canvas: {captureStream() { return {getVideoTracks: () => [track]}; }},
            video: {play: () => Promise.resolve(), requestPictureInPicture: () => Promise.resolve(vwin)}});
        q.raw.getImageData = (x, y, w, h) => { q.raw.calls.push(['getImageData', x, y, w, h]); return {width: w, height: h, data: read(x, y, w, h)}; };
        await turn();
        const t = q.readers['/live/stream'];
        const reads = () => q.raw.calls.filter(c => c[0] === 'getImageData').reduce((n, c) => n + c[3] * c[4], 0);
        t.push(helloOf(W, H)); t.push(frame(5, new Uint8Array([0, 0, 255]))); await turn(); q.paint();
        const atHello = reads();
        q.button('pictureInPicture').click(); await turn(); q.paint();
        const base = q.canvases.find(c => c.width === 112 && c.height === 150 && c.ctx.px);
        const same = look => worst(oldShow(oldRepaint(src, look), W, H, 112, 150), base.ctx.px);
        ok('pip (video, #616): made at the first hello without reading the screen; floating, its picture the old one within 1 (' +
           same({invert: false, clear: false, light: pictureLight(6, 80)}) + ')', !!base && atHello === W * H &&
           same({invert: false, clear: false, light: pictureLight(6, 80)}) <= 1);
        const r0 = reads(), warmth = q.elements.find(e => e.tag === 'input' && e.max === '24');
        warmth.listeners.pointerdown[0]({}); warmth.value = '20'; warmth.input(); q.paint();
        q.button('invert').click(); q.paint();
        ok('pip (video, #616): a look step while it floats reads nothing, its picture the old one within 1 (' +
           same({invert: true, clear: false, light: pictureLight(20, 80)}) + ')', reads() === r0 &&
           same({invert: true, clear: false, light: pictureLight(20, 80)}) <= 1);
    }
    // #616: what the page asks for at a 1920 x 2560 screen (the table in the pull request has the page
    // before it too): a look step no read of the screen, nothing made; a page turn one read of it.
    {
        const m = await memory(), screen = 1920 * 2560 * 4, mb = n => (n / 1e6).toFixed(2) + ' MB';
        ok('memory (#616): a Warmth step at Fit (' + m.view.join(' x ') + '): read ' + mb(m.step.read) + ', made ' + mb(m.step.made) +
           ', typed arrays ' + mb(m.step.arrays), m.step.read === 0 && m.step.made === 0 && m.step.arrays < 1024);
        ok('memory (#616): a page turn: read ' + mb(m.turn.read) + ' (the screen once), made ' + mb(m.turn.made) + ', typed arrays ' +
           mb(m.turn.arrays), m.turn.read <= screen && m.turn.made === 0 && m.turn.arrays < 1024);
    }
    // #616: video PiP where the capture would take frames by itself (no requestFrame): nothing made
    // at the first hello (a probe of one pixel aside, stopped at once); the press makes it, which
    // cannot float it yet, and the page says to press again; the next press floats it. An older
    // Firefox (no API: a capture at 30 a second always) makes it at the press too, shown at once.
    {
        const track = {stopped: 0, stop() { this.stopped++; }}, rates = [];
        let asked = 0;
        const vwin = {width: 80, height: 80, addEventListener() {}};
        const q = page(null, {
            window: {HTMLCanvasElement: {prototype: {captureStream() {}}}, HTMLVideoElement: {prototype: {requestPictureInPicture() {}}}},
            document: {pictureInPictureEnabled: true, pictureInPictureElement: null},
            canvas: {captureStream(f) { rates.push(f); return {getVideoTracks: () => [track]}; }},
            video: {play: () => Promise.resolve(), requestPictureInPicture: () => asked++ ? Promise.resolve(vwin) :
                Promise.reject(Object.assign(new Error('no frame yet'), {name: 'InvalidStateError'}))}});
        await turn();
        q.readers['/live/stream'].push(hello(1)); await turn(); q.paint();
        const pip = q.button('pictureInPicture'), note = q.elements.find(e => e.className === 'note');
        ok('pip (video, frames by themselves): nothing made at the first hello but a probe, stopped at once',
           !q.elements.some(e => e.tag === 'video') && rates.join() === '0' && track.stopped === 1);
        pip.click(); await turn(); await turn();
        ok('pip (video, frames by themselves): the press makes it (a capture at 30 a second), cannot float it yet, and says to press again',
           q.elements.some(e => e.tag === 'video') && rates.join() === '0,0,30' && pip['@aria-pressed'] === 'false' &&
           note.hidden === false && note.textContent === 'pipAgain');
        pip.click(); await turn(); await turn();
        ok('pip (video, frames by themselves): the next press floats it, the line gone', pip['@aria-pressed'] === 'true' && note.hidden === true);
    }
    {
        const fps = [];
        const q = page(null, {
            window: {HTMLCanvasElement: {prototype: {captureStream() {}}}, navigator: {userAgent: 'Mozilla/5.0 (X11) Gecko/20100101 Firefox/128.0'}},
            canvas: {captureStream(f) { fps.push(f); return {getVideoTracks: () => [{}]}; }}, video: {play: () => Promise.resolve()}});
        await turn();
        q.readers['/live/stream'].push(hello(1)); await turn(); q.paint();
        const made = q.elements.some(e => e.tag === 'video'), pip = q.button('pictureInPicture');
        pip.click(); await turn();
        const video = q.elements.find(e => e.tag === 'video');
        ok('pip (older Firefox): made at the press, not the first hello, and in the page at once', !made && fps.join() === '30' &&
           !!video && video.classList.contains('shown') && pip['@aria-pressed'] === 'true');
    }
    // #617: a tier that fails falls to the next, in pipTiers' order; where none floats the picture a
    // line beside the rail says so (and the rail does not fade while it shows), gone after 10 s.
    {
        const track = {requestFrame() {}};
        const vwin = {width: 80, height: 80, addEventListener() {}};
        const video = refuse => ({play: () => Promise.resolve(), requestPictureInPicture: () => refuse ?
            Promise.reject(Object.assign(new Error('refused'), {name: 'NotAllowedError'})) : Promise.resolve(vwin)});
        const vtier = {HTMLCanvasElement: {prototype: {captureStream() {}}}, HTMLVideoElement: {prototype: {requestPictureInPicture() {}}}};
        const docPip = how => ({documentPictureInPicture: {requestWindow() {
            if (how === 'throw') throw new Error('refused');
            return Promise.reject(new Error('refused'));
        }}});
        const pipBody = {className: '', style: {}, append() {}};
        const popWin = {document: {head: {append() {}}, body: pipBody, addEventListener() {}}, closed: false, innerWidth: 100, innerHeight: 100,
            devicePixelRatio: 1, focus() {}, addEventListener() {}, requestAnimationFrame() {}, close() { this.closed = true; }};
        const make = async (win, refuse) => {
            const q = page(null, {window: win, document: {pictureInPictureEnabled: true, pictureInPictureElement: null},
                canvas: {captureStream() { return {getVideoTracks: () => [track]}; }}, video: video(refuse)});
            await turn();
            q.readers['/live/stream'].push(hello(1)); q.readers['/live/stream'].push(batch(0, 1)); await turn(); q.paint();
            q.pip = q.elements.find(e => e.className === 'ic ic-pip');
            q.pip.click();
            for (let i = 0; i < 4; i++) await turn();
            q.paint();
            q.note = q.elements.find(e => e.className === 'note');
            return q;
        };
        let q = await make(Object.assign({open: () => null}, docPip('reject'), vtier), false);
        ok('pip (#617): Document PiP refused, the video floats instead', q.pip['@aria-pressed'] === 'true' && q.note.hidden);
        q = await make(Object.assign({open: () => popWin}, docPip('throw')), false);
        ok('pip (#617): Document PiP throwing, with no video PiP, the pop-out opens instead', pipBody.className.endsWith(' pip') &&
           q.pip['@aria-pressed'] === 'true' && q.note.hidden);
        // A browser's view on the Kindle's plain http address that floats no video and opens no window.
        q = await make(Object.assign({open: () => null}, vtier), true);
        ok('pip (#617): the video refused and the window refused, a line says nothing floats the picture', q.pip['@aria-pressed'] === 'false' &&
           q.note.hidden === false && q.note.textContent === 'pipNone');
        q.handlers.keydown({key: 'm'});
        q.advance(3000); q.intervals[0].fn();
        ok('pip (#617): the rail does not fade while the line shows', !q.toggles.some(x => x[0] === 'chrome-idle' && x[1]));
        q.timers.filter(x => x.ms === 10000).pop().fn();
        ok('pip (#617): the line goes after 10 s', q.note.hidden === true);
        q = await make({open: () => null}, false);
        ok('pip (#617): Pop out refused, the same line', q.note.hidden === false && q.note.textContent === 'pipNone');
    }
    // #616: a stream gone quiet. The Kindle pings after 15 s with nothing else to send, so 40 s of
    // nothing ends a stream and the page connects again, the new stream's hello drawing the whole
    // screen fresh; a ping keeps it; while the Kindle is asleep it may be quiet as long as it likes.
    {
        const q = page();
        await turn();
        let t = q.readers['/live/stream'];
        t.push(hello(1)); t.push(frame(5, new Uint8Array([0, 0, 255]))); t.push(batch(0, 1)); await turn(); q.paint();
        let pen = q.readers['/live/pen'];
        const tick = async () => { q.intervals[0].fn(); for (let i = 0; i < 4; i++) await turn(); };
        const ping = frame(4, new Uint8Array(0));
        q.advance(30000); t.push(ping); pen.push(ping); await turn();
        q.advance(30000); await tick();
        ok('quiet (#616): a ping keeps a stream (30 s, a ping, 30 s more)', !t.cancelled && !pen.cancelled);
        const timers = q.timers.length, asked = q.fetches.filter(u => u === '/live/stream').length;
        q.advance(11000); await tick();
        ok('quiet (#616): 40 s of nothing ends both streams', t.cancelled === true && pen.cancelled === true);
        q.timers.slice(timers).filter(x => x.ms === 500).forEach(x => x.fn());
        for (let i = 0; i < 4; i++) await turn();
        ok('quiet (#616): and the page connects again', q.fetches.filter(u => u === '/live/stream').length === asked + 1);
        t = q.readers['/live/stream'];
        q.view.ctx.calls = [];
        t.push(hello(1)); t.push(frame(5, new Uint8Array([1, 0, 255]))); await turn(); q.paint();
        ok('quiet (#616): the new stream\'s hello draws the whole screen fresh', q.view.ctx.calls.some(whole));
        for (let i = 0; i < 4; i++) await turn();
        pen = q.readers['/live/pen'];
        q.advance(120000); await tick();
        ok('quiet (#616): the Kindle asleep, two minutes of nothing keep the streams', !t.cancelled && !pen.cancelled);
        t.push(frame(5, new Uint8Array([0, 0, 255]))); await turn();
        q.advance(39000); await tick();
        ok('quiet (#616): awake again, the 40 s count from then', !t.cancelled && !pen.cancelled);
        q.advance(2000); await tick();
        ok('quiet (#616): and end them after', t.cancelled === true && pen.cancelled === true);
    }
    await safariChecks(ok);
};
module.exports.safari = safariChecks;
module.exports.drawn = drawnChecks;
module.exports.ages = agesChecks;
module.exports.memory = memory;
