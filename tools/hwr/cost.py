"""What a recognizer of given sizes costs (issue #404): its weights, and the multiply-adds the device
does per written character.

    cost.py                                       the default sizes (model.DEFAULTS)
    cost.py --hidden 128 --layers 4 --stride 4    any sizes; the others stay at their defaults
    cost.py --grid                                README.md's grid
    cost.py --measure DATA [--mix fonts=1,uji=1] [--joined 1]   rows per character measured on training ink

Multiply-adds per frame (one frame per `stride` feature rows):

    convolution   conv * kernel * n_features
    each layer    2 directions * 4 * hidden * (inputs + hidden), inputs = conv for the first layer
                  and 2 * hidden for the others
    output        n_out * 2 * hidden

times rows per character / stride. Rows per character is 25 by default: synthetic training ink
measures 24.5, words in the UJI writers' characters 21.4 (--measure), the UNIPEN validation
writers' joined writing 21.0. The sigmoids, tanhs and
the other per-cell arithmetic (about 10 * hidden per direction, layer and frame) are left out.

Weights: PyTorch counts two biases per LSTM gate row, model.bin stores their sum; both are printed.
"""

import argparse

import model as M

ROWS_PER_CHAR = 25.0


def config(**sizes):
    return dict(M.DEFAULTS, **{k: v for k, v in sizes.items() if v is not None})


def params(cfg):
    """(PyTorch's count, model.bin's count)."""
    c = cfg
    total = c["conv"] * c["kernel"] * c["n_features"] + c["conv"]
    stored = total
    for layer in range(c["layers"]):
        n_in = c["conv"] if layer == 0 else 2 * c["hidden"]
        g = 4 * c["hidden"]
        total += 2 * (g * n_in + g * c["hidden"] + 2 * g)
        stored += 2 * (g * n_in + g * c["hidden"] + g)
    out = c["n_out"] * 2 * c["hidden"] + c["n_out"]
    return total + out, stored + out


def macs_per_frame(cfg):
    c = cfg
    m = c["conv"] * c["kernel"] * c["n_features"]
    for layer in range(c["layers"]):
        n_in = c["conv"] if layer == 0 else 2 * c["hidden"]
        m += 2 * 4 * c["hidden"] * (n_in + c["hidden"])
    return m + c["n_out"] * 2 * c["hidden"]


def macs_per_char(cfg, rows_per_char=ROWS_PER_CHAR):
    return macs_per_frame(cfg) * rows_per_char / cfg["stride"]


def line(cfg, rows_per_char=ROWS_PER_CHAR):
    total, stored = params(cfg)
    return ("conv %3d kernel %d stride %d hidden %3d layers %d | parameters %9s (model.bin %9s, f16 %5.2f MB)"
            " | frames/char %4.1f | multiply-adds/char %6.2f M"
            % (cfg["conv"], cfg["kernel"], cfg["stride"], cfg["hidden"], cfg["layers"], format(total, ","),
               format(stored, ","), stored * 2 / 1e6, rows_per_char / cfg["stride"],
               macs_per_char(cfg, rows_per_char) / 1e6))


# README.md's grid: (conv, stride, hidden, layers).
GRID = [
    (64, 3, 64, 3), (64, 3, 96, 3), (64, 3, 128, 3), (96, 3, 128, 3), (64, 3, 96, 5),
    (64, 4, 128, 4), (64, 3, 160, 2), (128, 3, 256, 4),
]


def measure(data, mix, n=2000, seed=5, joined=0.0):
    """Rows per character of n training units of each source in `mix`, with no augmentation;
    `joined` is the fonts source's share in synth.py's hand 2, as train.py's --joined."""
    import numpy as np
    import data as D
    import features
    out = {}
    for name in D.parse_mix(mix):
        src = D.source(name, data, joined=joined)
        rng = np.random.default_rng(seed)
        rows = chars = 0
        while chars == 0 or n > 0:
            got = src.sample(rng, 48)
            if got is None:
                continue
            strokes, t, _ = got
            rows += len(features.features(strokes))
            chars += len(t)
            n -= 1
        out[name] = rows / chars
    return out


def main():
    ap = argparse.ArgumentParser()
    for k in ("conv", "kernel", "stride", "hidden", "layers", "n_out", "n_features"):
        ap.add_argument("--" + k, type=int)
    ap.add_argument("--rows-per-char", type=float, default=ROWS_PER_CHAR)
    ap.add_argument("--grid", action="store_true")
    ap.add_argument("--measure", metavar="DATA")
    ap.add_argument("--mix", default="fonts=1,uji=1")
    ap.add_argument("--joined", type=float, default=0.0, help="with --measure: the fonts source's share in hand 2")
    a = ap.parse_args()
    if a.measure:
        for name, v in measure(a.measure, a.mix, joined=a.joined).items():
            print("%-8s %.1f rows per character" % (name, v))
        return
    sizes = {k: getattr(a, k) for k in ("conv", "kernel", "stride", "hidden", "layers", "n_out", "n_features")}
    if a.grid:
        for conv, stride, hidden, layers in GRID:
            print(line(config(**dict(sizes, conv=conv, stride=stride, hidden=hidden, layers=layers)), a.rows_per_char))
        return
    print(line(config(**sizes), a.rows_per_char))


if __name__ == "__main__":
    main()
