"""Write a trained recognizer as a recognizer package, and read one back (issue #404).

    export.py --data DIR --run NAME --out FOLDER --id ID --version X.Y.Z [--dtype f32|f16] [--lm FILE]
    export.py --fixture FOLDER        the tiny random model and its expected numbers (fixtures/)

A package is FOLDER/package.yaml and one artifact, FOLDER/model.bin. README.md describes model.bin;
`read_model` and `run` below are that description as code, in plain array arithmetic with no
PyTorch, and are what the on-device runtime has to match. An export runs both and refuses to
finish when PyTorch and `run` disagree.
"""

import argparse
import hashlib
import json
import os
import struct
import sys

import numpy as np

import features
import text

MAGIC = b"GRMHWR\x00\x01"
LM_MAGIC = b"GRMHLM\x00\x01"     # lm.py's
LEXICON_WORDS = 20000
SOURCE_NAMES = (("fonts", "synthetic ink"), ("uji", "UJI Pen Characters (v2)"), ("unipen", "UNIPEN Train-R01/V07"),
                ("donated", "handwriting donated under CC0"))


def tensors_of(state, cfg):
    """The weights in file order, as float arrays."""
    g = lambda k: state[k].detach().cpu().numpy().astype(np.float64)
    out = [g("conv.weight").transpose(0, 2, 1), g("conv.bias")]       # [conv][kernel][n_features]
    for layer in range(cfg["layers"]):
        for suffix in ("", "_reverse"):
            k = "l%d%s" % (layer, suffix)
            out += [g("lstm.weight_ih_" + k), g("lstm.weight_hh_" + k),
                    g("lstm.bias_ih_" + k) + g("lstm.bias_hh_" + k)]
    out += [g("out.weight"), g("out.bias")]
    return out


def shapes_of(cfg):
    h, shapes = cfg["hidden"], [(cfg["conv"], cfg["kernel"], cfg["n_features"]), (cfg["conv"],)]
    for layer in range(cfg["layers"]):
        n_in = cfg["conv"] if layer == 0 else 2 * h
        shapes += [(4 * h, n_in), (4 * h, h), (4 * h,)] * 2
    return shapes + [(cfg["n_out"], 2 * h), (cfg["n_out"],)]


def write_model(path, cfg, tensors, dtype="f32", lexicon=(), lm=b""):
    """lm: a language model file's bytes (lm.py's), carried after the word list; the header names its length only
    when there is one, so a model without one is the file it always was."""
    lex = "".join(w + "\n" for w in lexicon).encode()
    if lm and lm[:8] != LM_MAGIC:
        raise ValueError("not a language model file")
    head = {
        "format": 1, "features": features.SPEC_VERSION, "step": features.STEP,
        "n_features": cfg["n_features"], "conv": cfg["conv"], "kernel": cfg["kernel"], "stride": cfg["stride"],
        "hidden": cfg["hidden"], "layers": cfg["layers"], "n_out": cfg["n_out"], "dtype": dtype,
        "alphabet": " ".join("%x" % ord(c) for c in text.ALPHABET), "lexicon": len(lex),
    }
    if lm:
        head["lm"] = len(lm)
    header = "".join("%s=%s\n" % kv for kv in head.items()).encode()
    header += b"\n" * (-(len(MAGIC) + 4 + len(header)) % 4)
    np_type = {"f32": "<f4", "f16": "<f2"}[dtype]
    with open(path, "wb") as f:
        f.write(MAGIC + struct.pack("<I", len(header)) + header)
        for t, shape in zip(tensors, shapes_of(cfg)):
            assert t.shape == shape, (t.shape, shape)
            f.write(t.astype(np_type).tobytes())
        f.write(lex)
        f.write(lm)


def read_model(path):
    """(cfg, alphabet, tensors, lexicon), refusing a file that is not exactly what its header says."""
    blob = open(path, "rb").read()
    if blob[:8] != MAGIC:
        raise ValueError("not a recognizer model")
    n = struct.unpack("<I", blob[8:12])[0]
    head = dict(line.split("=", 1) for line in blob[12:12 + n].decode().split("\n") if line)
    if head["format"] != "1" or head["features"] != str(features.SPEC_VERSION):
        raise ValueError("a format or feature spec this reader does not know")
    cfg = {k: int(head[k]) for k in ("n_features", "conv", "kernel", "stride", "hidden", "layers", "n_out")}
    alphabet = [chr(int(v, 16)) for v in head["alphabet"].split(" ")]
    if len(alphabet) != cfg["n_out"] - 1:
        raise ValueError("alphabet and outputs differ")
    np_type, size = {"f32": ("<f4", 4), "f16": ("<f2", 2)}[head["dtype"]]
    at, tensors = 12 + n, []
    for shape in shapes_of(cfg):
        count = int(np.prod(shape))
        tensors.append(np.frombuffer(blob, np_type, count, at).astype(np.float32).reshape(shape))
        at += count * size
    lex, lm = int(head["lexicon"]), int(head.get("lm", "0"))
    if at + lex + lm != len(blob):
        raise ValueError("size differs from the header's")
    if lm and blob[at + lex:at + lex + 8] != LM_MAGIC:
        raise ValueError("the language model it carries is not one")
    return cfg, alphabet, tensors, blob[at:at + lex].decode().split("\n")[:-1] if lex else []


def read_model_lm(path):
    """The language model file a model carries (its bytes), or None."""
    blob = open(path, "rb").read()
    n = struct.unpack("<I", blob[8:12])[0]
    head = dict(line.split("=", 1) for line in blob[12:12 + n].decode().split("\n") if line)
    lm = int(head.get("lm", "0"))
    return blob[len(blob) - lm:] if lm else None


def _sigmoid(v):
    return 1.0 / (1.0 + np.exp(-v))


def _lstm(x, w_ih, w_hh, b, h_size, backward):
    """One direction of one layer: x (T, n_in) to (T, hidden). Gates in the order i, f, g, o."""
    out = np.zeros((len(x), h_size), dtype=np.float32)
    h = np.zeros(h_size, dtype=np.float32)
    c = np.zeros(h_size, dtype=np.float32)
    for t in (range(len(x) - 1, -1, -1) if backward else range(len(x))):
        z = w_ih @ x[t] + w_hh @ h + b
        i, f = _sigmoid(z[:h_size]), _sigmoid(z[h_size:2 * h_size])
        g, o = np.tanh(z[2 * h_size:3 * h_size]), _sigmoid(z[3 * h_size:])
        c = f * c + i * g
        h = o * np.tanh(c)
        out[t] = h
    return out


def run(cfg, tensors, x):
    """Feature rows (T, n_features) to log-probabilities (T', n_out)."""
    k, stride, pad = cfg["kernel"], cfg["stride"], cfg["kernel"] // 2
    it = iter(tensors)
    w, b = next(it), next(it)
    padded = np.zeros((len(x) + 2 * pad, cfg["n_features"]), dtype=np.float32)
    padded[pad:pad + len(x)] = x
    frames = (len(x) + 2 * pad - k) // stride + 1
    h = np.zeros((frames, cfg["conv"]), dtype=np.float32)
    for t in range(frames):
        window = padded[t * stride:t * stride + k]                  # (kernel, n_features)
        h[t] = np.maximum(0.0, (w * window).sum(axis=(1, 2)) + b)
    for _ in range(cfg["layers"]):
        fw = _lstm(h, next(it), next(it), next(it), cfg["hidden"], False)
        bw = _lstm(h, next(it), next(it), next(it), cfg["hidden"], True)
        h = np.concatenate([fw, bw], axis=1)
    w, b = next(it), next(it)
    z = h @ w.T + b
    z = z - z.max(axis=1, keepdims=True)
    return z - np.log(np.exp(z).sum(axis=1, keepdims=True))


def best_path(logp, alphabet):
    out, prev = [], 0
    for v in logp.argmax(axis=1):
        if v != prev and v != 0:
            out.append(alphabet[v - 1])
        prev = v
    return "".join(out)


def trained_on(data, run):
    """(sources, unknown): the sources a run and the runs it started from (--init) trained on, as
    SOURCE_NAMES names, and the first run on the way whose sources are not recorded, or None. A run
    folder without args.json (a1 and a2 came before train.py wrote one) records none; --init with a
    .pt file is followed to the folder that holds it, and a weight average (average.py) to each of
    its parts."""
    import data as D
    found, seen, todo = set(), set(), [os.path.join(data, "runs", run)]
    while todo:
        folder = todo.pop(0)
        if os.path.abspath(folder) in seen:
            continue
        seen.add(os.path.abspath(folder))
        path = os.path.join(folder, "args.json")
        if not os.path.exists(path):
            return [name for key, name in SOURCE_NAMES if key in found], folder
        rec = json.load(open(path))
        here = set()
        for mix in (rec["mix"], D.parse_mix(rec["args"]["mix"])):
            here |= {k for k, v in mix.items() if v > 0}
        # The sources two sources write with: chars in the fonts and (--chars-uji) in UJI's
        # characters, unipen_chars in UNIPEN's.
        if "chars" in here:
            here |= {"fonts"} | ({"uji"} if rec["args"].get("chars_uji", 0) > 0 else set())
        if "unipen_chars" in here:
            here.add("unipen")
        found |= here
        todo += [os.path.join(data, "runs", part["run"]) for part in rec.get("average", ())]
        init = rec["args"].get("init")
        if not init and rec.get("resumed"):                 # a resume keeps the first command line
            words = rec.get("command", "").replace("--init=", "--init ").split()
            init = words[words.index("--init") + 1] if "--init" in words[:-1] else None
        if init:
            todo.append(os.path.dirname(init) if init.endswith(".pt") else os.path.join(data, "runs", init))
    return [name for key, name in SOURCE_NAMES if key in found], None


def description_of(sources):
    said = "Reads handwritten English for Find."
    if sources:
        said += " Trained on %s." % (sources[0] if len(sources) == 1 else
                                     "%s and %s" % (", ".join(sources[:-1]), sources[-1]))
    return said


def package_yaml(folder, pid, version, name, description):
    blob = open(os.path.join(folder, "model.bin"), "rb").read()
    with open(os.path.join(folder, "package.yaml"), "w") as f:
        f.write("name: %s\nid: %s\nversion: %s\ntype: recognizer\nauthor: Grimoire\n"
                "description: %s\nlicense: GPL-3.0-or-later\nplatforms: [all]\n"
                "artifact:\n  path: model.bin\n  sha256: %s\n  size: %d\n"
                % (name, pid, version, description, hashlib.sha256(blob).hexdigest(), len(blob)))


def export(a):
    import torch
    import data as D
    import model as M
    ck = torch.load(os.path.join(a.data, "runs", a.run, "best.pt"), map_location="cpu")
    net = M.Recognizer(**ck["cfg"])
    net.load_state_dict(ck["state"])
    net.eval()
    _, corpus = D.load(a.data, False, False)
    os.makedirs(a.out, exist_ok=True)
    path = os.path.join(a.out, "model.bin")
    lm = open(a.lm, "rb").read() if a.lm else b""
    write_model(path, net.cfg, tensors_of(ck["state"], net.cfg), a.dtype, corpus.words[:LEXICON_WORDS], lm)
    cfg, alphabet, tensors, _ = read_model(path)
    worst, same = 0.0, 0
    items = D.test_set(a.data, True, 20, 7)
    for x, _ in items:
        with torch.no_grad():
            ref, _ = net(torch.from_numpy(x)[None], torch.tensor([len(x)]))
        got = run(cfg, tensors, x)
        worst = max(worst, float(np.abs(got - ref[0].numpy()).max()))
        same += best_path(got, alphabet) == best_path(ref[0].numpy(), alphabet)
    limit = 1e-3 if a.dtype == "f32" else 0.5
    print("PyTorch against run(): largest difference %.2g in a log-probability, %d of %d units read the same"
          % (worst, same, len(items)))
    if worst > limit or (a.dtype == "f32" and same != len(items)):
        raise SystemExit("the exported model does not match the trained one")
    sources, unknown = trained_on(a.data, a.run)
    if unknown:
        print("warning: %s records no training sources (no args.json); package.yaml names only those the runs "
              "after it record: %s. Add the others by hand." % (unknown, ", ".join(sources) or "none"),
              file=sys.stderr)
    package_yaml(a.out, a.id, a.version, "Handwriting (English)", description_of(sources))
    print("%s: %d bytes" % (path, os.path.getsize(path)))


def fixture(folder):
    """A tiny model of random weights, three units of synthetic ink and the numbers `run` gives for
    them: the on-device runtime's test, which needs no trained weights."""
    import decode
    rng = np.random.default_rng(404)
    cfg = dict(n_features=features.N_FEATURES, conv=6, kernel=7, stride=3, hidden=5, layers=2, n_out=len(text.ALPHABET) + 1)
    tensors = [rng.uniform(-0.6, 0.6, s) for s in shapes_of(cfg)]
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, "model.bin")
    write_model(path, cfg, tensors, "f32", ["the", "and", "of"])
    cfg, alphabet, tensors, lexicon = read_model(path)
    # Ink drawn here from straight and curved strokes, so the fixture needs no font file.
    units = []
    for n_strokes in (1, 3, 7):
        strokes, x0 = [], 300.0
        for _ in range(n_strokes):
            n = int(rng.integers(1, 40))
            t = np.linspace(0.0, 1.0, n)
            r, ph = rng.uniform(5.0, 40.0), rng.uniform(0.0, 6.28)
            s = np.stack([x0 + r * np.cos(6.28 * t * rng.uniform(0.2, 1.5) + ph) + 30.0 * t,
                          900.0 + r * np.sin(6.28 * t * rng.uniform(0.2, 1.5) + ph)], axis=1)
            strokes.append(np.round(s, 2))
            x0 += rng.uniform(10.0, 90.0)
        fe = features.features(strokes)
        logp = run(cfg, tensors, fe)
        units.append({
            "strokes": [s.tolist() for s in strokes],
            "frame": [round(v, 4) for v in features.frame(strokes)],
            "features": np.round(fe, 5).tolist(),
            "frames": len(logp),
            "best": logp.argmax(axis=1).tolist(),
            "logp_first": np.round(logp[0], 4).tolist(),
            "logp_last": np.round(logp[-1], 4).tolist(),
            "text": best_path(logp, alphabet),
            "confidence": round(decode.confidence(logp), 6),
        })
    with open(os.path.join(folder, "expected.json"), "w") as f:
        json.dump({"spec": features.SPEC_VERSION, "units": units}, f, separators=(",", ":"))
        f.write("\n")
    print("fixture: %d bytes of model, %d units" % (os.path.getsize(path), len(units)))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data")
    ap.add_argument("--run")
    ap.add_argument("--out")
    ap.add_argument("--id", default="org.grimoire.hwr.en")
    ap.add_argument("--version", default="0.1.0")
    ap.add_argument("--dtype", default="f32", choices=["f32", "f16"])
    ap.add_argument("--lm", help="a language model file (lm.py's) for the model to carry after its word list")
    ap.add_argument("--fixture")
    a = ap.parse_args()
    if a.fixture:
        fixture(a.fixture)
    else:
        export(a)


if __name__ == "__main__":
    main()
