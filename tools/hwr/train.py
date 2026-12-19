"""Train the recognizer (issue #404).

    train.py --data DIR --run NAME [--steps 5000] [--device mps] [--workers 6] [--mix fonts=0.7,uji=0.3]
    train.py --data DIR --run NAME --resume [--steps 20000]   go on from last.pt (a longer run too)
    train.py --data DIR --run NAME --init OTHER               start from another run's best weights
    train.py ... --mix fonts=0.4,uji=0.2,unipen=0.4 [--unipen-cats cursive,text] [--joined 0.5]
    train.py ... --mix fonts=0.25,uji=0.15,unipen=0.5,chars=0.05,unipen_chars=0.05   characters alone
    train.py ... --mix fonts=0.3,unipen=0.5,donated=0.2 [--donated w02]   a writer's own sheets too

Every --eval-every steps (500) the averaged weights (--ema) are measured by CTC's best path on:

    fonts_seen   the training fonts, held-out text                      how well it fits
    fonts_held   the held-out fonts, held-out text                      a guard
    chars_held   characters alone or apart and numbers, held-out fonts  reported
    uji_test     words in the characters of the UJI set's 20 test writers   a guard
    uji_val      words in the characters of its 6 validation writers    chooses best.pt without UNIPEN
    unipen_val   the UNIPEN validation writers (unipen.py, when there)  chooses best.pt
    unipen_val_chars, unipen_val_digits   their characters and digits written alone   reported
    donated_val  the held-out rows of the --donated writers' sheets      when the mix names donated

best.pt holds the weights with the lowest error on the set --select names (by default unipen_val
when it is there, else uji_val). The guards are reported and never chosen on.

Writes DIR/runs/NAME/: args.json (every setting, the commit), log.jsonl (one line per report),
last.pt (all a resume needs) and best.pt. Nothing is written inside the repository. A run's name
is never reused: a folder that exists is refused unless --resume, which takes the run's own
settings from args.json and any flag given again on the command line over them.

README.md, "Training", has what each setting does and the grid to try first.
"""

import argparse
import copy
import json
import math
import os
import subprocess
import sys
import time

import torch

import augment
import cost
import data as D
import model as M
import text

FIXED = ("data", "run", "resume", "init")      # never taken from a resumed run's args.json


def evaluate(net, items, device, batch=200):
    """Character error rate and the share of units read without an error, by CTC's best path."""
    net.eval()
    errs = chars = exact = 0
    order = sorted(range(len(items)), key=lambda i: len(items[i][0]))
    with torch.no_grad():
        for i in range(0, len(order), batch):
            part = [items[j] for j in order[i:i + batch]]
            x, n, _, _ = D.collate(part)
            logp, frames = net(x.to(device), n.to(device))
            for ids, (_, t) in zip(M.greedy(logp, frames), part):
                e = D.edit_distance(text.decode(ids), t)
                errs += e
                chars += len(t)
                exact += e == 0
    return errs / chars, exact / len(items)


def _one_cycle(i, a, first, middle, last):
    """PyTorch's OneCycleLR, 5% up: from first to middle and on to last, both along a cosine."""
    up = 0.05 * a.steps - 1
    if i <= up:
        f, start, stop = i / max(up, 1e-9), first, middle
    else:
        f, start, stop = (i - up) / max(a.steps - 1 - up, 1e-9), middle, last
    return stop + (start - stop) * 0.5 * (1.0 + math.cos(math.pi * min(f, 1.0)))


def beta1_at(i, a):
    """AdamW's first beta for update i: cycled from 0.95 to 0.85 and back under --sched onecycle,
    as the first runs' OneCycleLR did; else AdamW's 0.9."""
    return _one_cycle(i, a, 0.95, 0.85, 0.95) if a.sched == "onecycle" else 0.9


def lr_at(i, a):
    """The learning rate of update i (0 is the first)."""
    if a.sched == "onecycle":
        # The first runs' schedule: from lr / 25 up to lr and down to lr / 250000.
        return _one_cycle(i, a, a.lr / 25.0, a.lr, a.lr / 25.0 / 1e4)
    if i < a.warmup:
        return a.lr * (i + 1) / a.warmup
    if a.sched == "constant":
        return a.lr
    f = min(1.0, (i - a.warmup) / max(1, a.steps - a.warmup))
    end = a.lr * a.lr_end
    return end + (a.lr - end) * 0.5 * (1.0 + math.cos(math.pi * f))


def eval_sets(a):
    """{name: [(features, text), ...]}, built once."""
    import features
    sets = {"fonts_seen": D.test_set(a.data, False, a.test, 1001),
            "fonts_held": D.test_set(a.data, True, a.test, 1002)}
    if a.kinds:
        sets["chars_held"] = D.chars_set(a.data, a.test, 1004)[0]
    if os.path.exists(os.path.join(a.data, "uji", "ujipenchars2.txt")):
        import uji
        sets["uji_test"] = uji.units(a.data, a.test, 2001, "test")
        sets["uji_val"] = uji.units(a.data, a.val, 2003, "val")
    if os.path.exists(os.path.join(os.path.dirname(os.path.abspath(__file__)), "unipen.py")):
        val = [(features.features(s), t) for s, t in D.unipen_validation(a.data, a.val, 2005)]
        val = [(x, t) for x, t in val if len(x) and t]
        if val:
            sets["unipen_val"] = val
        if a.kinds and val:
            for name, units in D.unipen_kinds(a.data, a.val, 2006).items():
                sets[name] = [(x, t) for x, t in ((features.features(s), t) for s, t in units) if len(x) and t]
    if "donated" in D.parse_mix(a.mix):
        val = [(features.features(s), t) for s, t in D.donated_validation(a.data, donated_writers(a))]
        val = [(x, t) for x, t in val if len(x) and t]
        if val:
            sets["donated_val"] = val
    return sets


def donated_writers(a):
    return tuple(w for w in a.donated.split(",") if w) or D.DONATED_WRITERS


def check_donated(a, mix):
    """The donated source as the workers will make it, before the run's folder is: a test writer, a
    missing file, no row to train on, or --warm with donated alone in the mix stops the run (no row
    is as short as the 6 characters --warm starts at, and a row cannot be cut; a resumed run is
    checked by the stream). Prints the rows trained on."""
    src = D.Donated(a.data, donated_writers(a))
    first = D.limit_at(0, a.warm)
    if len(mix) == 1 and not a.resume and first < src.shortest:
        raise SystemExit("--warm starts at units of %d characters, and the donated rows cannot be cut: the "
                         "shortest is %d. Leave out --warm, or mix in fonts or uji." % (first, src.shortest))
    print("donated: %d rows of %s to train on, %d to %d points%s" % (
        len(src.units), ", ".join(donated_writers(a)), min(src.points), max(src.points),
        "; %d left out, over %d points" % (src.too_long, src.max_t) if src.too_long else ""), flush=True)
    return src


def options():
    ap = argparse.ArgumentParser(description="Train the handwriting recognizer. README.md, Training.")
    ap.add_argument("--data", required=True)
    ap.add_argument("--run", required=True)
    ap.add_argument("--resume", action="store_true", help="go on from DATA/runs/RUN/last.pt")
    ap.add_argument("--init", help="start from this run's best.pt (or a .pt path); its sizes are used")
    ap.add_argument("--steps", type=int, default=5000)
    ap.add_argument("--batch", type=int, default=256)
    ap.add_argument("--workers", type=int, default=6)
    ap.add_argument("--device", default="auto")
    ap.add_argument("--seed", type=int, default=1)
    g = ap.add_argument_group("data")
    g.add_argument("--mix", default="fonts=0.7,uji=0.3", help="sources and their shares: fonts, uji, unipen, chars, unipen_chars, donated")
    g.add_argument("--real", type=float, help="UJI's share of all units, the rest fonts: --mix fonts=1-R,uji=R")
    g.add_argument("--unipen", type=float, help="UNIPEN's share of all units, with --real: --mix fonts=1-R-U,uji=R,unipen=U")
    g.add_argument("--unipen-cats", default="", help="the UNIPEN categories trained on, comma separated (default all)")
    g.add_argument("--joined", type=float, default=0.0,
                   help="share of the fonts source's units in synth.py's joined hand (hand 2); 0: hand 1 alone")
    g.add_argument("--chars-kinds", default=",".join("%s=%g" % kv for kv in text.CHARS_KINDS.items()),
                   help="the chars source's kinds of unit and their shares: lone, spaced, digits")
    g.add_argument("--chars-gap", default="%g,%g" % D.CHARS_GAP,
                   help="low,high: the chars source's spaces, in x-heights beyond the writer's gap between letters")
    g.add_argument("--chars-uji", type=float, default=0.3,
                   help="share of the chars source's units in UJI training writers' characters, the rest in fonts")
    g.add_argument("--unipen-chars-cats", default="",
                   help="the unipen_chars source's categories, comma separated (default all four written alone)")
    g.add_argument("--unipen-chars-even", type=int, default=0,
                   help="1: the unipen_chars source draws each category as often as the others; "
                        "0: as the release holds them")
    g.add_argument("--warm", type=int, default=0, help="steps over which the longest unit grows to full length")
    g.add_argument("--donated", default=",".join(D.DONATED_WRITERS),
                   help="the writers of donated sheets (DATA/real/WRITER.jsonl) the donated source trains on, "
                        "comma separated; their held-out rows are donated_val; a set's test slice (data.test_row) is never read.")
    g = ap.add_argument_group("augmentation for real pens (augment.py)")
    g.add_argument("--aug", type=float, default=0.5, help="share of units bent; 0 turns it off")
    g.add_argument("--aug-sources", default="fonts,uji,unipen,chars,unipen_chars,donated")
    for k, v in augment.DEFAULTS.items():
        flag = "--aug-" + k.replace("_", "-")
        if isinstance(v, tuple):
            g.add_argument(flag, default=",".join("%g" % x for x in v), help="low,high")
        else:
            g.add_argument(flag, type=float, default=v)
    g = ap.add_argument_group("optimizer")
    g.add_argument("--lr", type=float, default=3e-3, help="the peak learning rate")
    g.add_argument("--sched", default="cosine", choices=["cosine", "onecycle", "constant"])
    g.add_argument("--warmup", type=int, default=300, help="steps up from 0 to --lr (cosine, constant)")
    g.add_argument("--lr-end", type=float, default=0.02, help="the last step's rate, as a share of --lr (cosine)")
    g.add_argument("--wd", type=float, default=1e-4, help="AdamW's weight decay")
    g.add_argument("--clip", type=float, default=5.0, help="the gradient's norm is held to this; 0: not held")
    g.add_argument("--ema", type=float, default=0.999, help="weight averaging's decay; 0: the raw weights")
    g.add_argument("--forget-bias", type=float, default=1.0, help="the LSTMs' forget gate bias at the start")
    g.add_argument("--ortho", type=int, default=1, help="1: orthogonal recurrent weights at the start")
    g.add_argument("--torch-init", action="store_true", help="PyTorch's own start (the first runs')")
    g = ap.add_argument_group("evaluation")
    g.add_argument("--eval-every", "--report", dest="eval_every", type=int, default=500)
    g.add_argument("--test", type=int, default=2000, help="units in each test set")
    g.add_argument("--val", type=int, default=2000, help="units in each validation set")
    g.add_argument("--select", default="auto", help="the set best.pt is chosen on: auto, uji_val, unipen_val, ...")
    g.add_argument("--kinds", type=int, default=1,
                   help="1: also report chars_held, unipen_val_chars and unipen_val_digits (never chosen on)")
    g = ap.add_argument_group("model (sizes are data in model.bin; cost.py prints what they cost)")
    for k, v in M.DEFAULTS.items():
        if k not in ("n_features", "n_out"):
            g.add_argument("--" + k, type=type(v), default=v)
    return ap


def parse():
    ap = options()
    a = ap.parse_args()
    out = os.path.join(a.data, "runs", a.run)
    if a.resume:
        saved = json.load(open(os.path.join(out, "args.json")))["args"]
        ap.set_defaults(**{k: v for k, v in saved.items() if k not in FIXED})
        a = ap.parse_args()
    elif os.path.exists(out):
        raise SystemExit("%s exists: choose another --run, or --resume it" % out)
    if a.real is not None or a.unipen is not None:
        r, u = a.real or 0.0, a.unipen or 0.0
        a.mix = "fonts=%g,uji=%g,unipen=%g" % (1.0 - r - u, r, u)
        a.real = a.unipen = None
    a.select = {"held": "fonts_held", "unipen": "unipen_val"}.get(a.select, a.select)
    return a, out


def main():
    a, out = parse()
    mix = D.parse_mix(a.mix)
    aug = {}
    for k, v in augment.DEFAULTS.items():
        got = getattr(a, "aug_" + k)
        aug[k] = tuple(float(x) for x in got.split(",")) if isinstance(v, tuple) else got
    cats = [c for c in a.unipen_cats.split(",") if c]
    if cats:
        bad = sorted(set(cats) - set(D._unipen_module().CATS))
        if bad:
            raise SystemExit("--unipen-cats: not categories of unipen.py: %s" % ",".join(bad))
    if "unipen" in mix:
        D._unipen(a.data, cats or None)     # here, not first in a worker: no units built stops the run
    if "donated" in mix:
        check_donated(a, mix)
    chars = dict(kinds=text.parse_shares(a.chars_kinds, text.CHARS_KINDS, "--chars-kinds"),
                 gap=tuple(float(v) for v in a.chars_gap.split(",")), uji=a.chars_uji)
    if len(chars["gap"]) != 2 or not 0 < chars["gap"][0] <= chars["gap"][1]:
        raise SystemExit("--chars-gap: two numbers, 0 < low <= high")
    unipen_chars = dict(cats=[c for c in a.unipen_chars_cats.split(",") if c] or None, even=bool(a.unipen_chars_even))
    if "unipen_chars" in mix:
        got = D.UnipenChars(a.data, **unipen_chars)
        print("unipen_chars: %d training units (%s; %d left out: the same ink as a validation unit), drawn %s"
              % (len(got.units), ", ".join("%s %d" % kv for kv in got.counts.items()), got.dropped,
                 "evenly by category" if got.even else "as the release holds them"), flush=True)
    if a.device == "auto":
        a.device = "mps" if torch.backends.mps.is_available() else "cpu"
    device = torch.device(a.device)
    torch.manual_seed(a.seed)

    cfg = {k: getattr(a, k) for k in M.DEFAULTS if hasattr(a, k)}
    start = None
    if a.init and not a.resume:
        path = a.init if a.init.endswith(".pt") else os.path.join(a.data, "runs", a.init, "best.pt")
        start = torch.load(path, map_location="cpu")
        cfg = dict(start["cfg"], dropout=a.dropout)
        for k in ("conv", "kernel", "stride", "hidden", "layers"):
            setattr(a, k, cfg[k])
    net = M.Recognizer(**cfg).to(device)
    if not a.torch_init:
        M.init_lstm(net, a.forget_bias, bool(a.ortho))
    if start:
        net.load_state_dict(start["state"])
    ema = None
    if a.ema > 0:
        ema = copy.deepcopy(net)
        for p in ema.parameters():
            p.requires_grad_(False)
    opt = torch.optim.AdamW(net.parameters(), lr=lr_at(0, a), weight_decay=a.wd)

    params = sum(p.numel() for p in net.parameters())
    macs = cost.macs_per_char(net.cfg)
    step0, best, best_step, done_units, done_minutes = 0, None, 0, 0, 0.0
    sets = eval_sets(a)
    select = a.select
    if select == "auto":
        select = "unipen_val" if "unipen_val" in sets else "uji_val" if "uji_val" in sets else "fonts_seen"
    if select not in sets:
        raise SystemExit("--select %s: no such set (%s)" % (select, ", ".join(sets)))
    print("evaluating %s; best.pt by %s" % (", ".join("%s %d" % (k, len(v)) for k, v in sets.items()), select),
          flush=True)
    if a.resume:
        ck = torch.load(os.path.join(out, "last.pt"), map_location="cpu")
        net.load_state_dict(ck["raw"])
        if ema is not None:
            ema.load_state_dict(ck["state"])
        opt.load_state_dict(ck["opt"])
        step0, best, best_step = ck["step"], ck["best"], ck["best_step"]
        done_units, done_minutes = ck["row"]["units"], ck["row"]["minutes"]
        if step0 >= a.steps:
            raise SystemExit("%s is at step %d already: give a larger --steps" % (a.run, step0))
        print("resuming at step %d" % step0, flush=True)
    else:
        os.makedirs(out)
    try:
        commit = subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, text=True,
                                cwd=os.path.dirname(os.path.abspath(__file__))).stdout.strip()
    except OSError:
        commit = ""
    record = dict(args=vars(a), mix=mix, aug=aug, chars=dict(chars, gap=list(chars["gap"])), commit=commit,
                  params=params, macs_per_char=macs, command=" ".join(sys.argv))
    if a.resume:
        first = json.load(open(os.path.join(out, "args.json")))
        record = dict(first, args=vars(a), resumed=first.get("resumed", []) + [
            dict(step=step0, commit=commit, command=" ".join(sys.argv))])
    with open(os.path.join(out, "args.json"), "w") as f:
        json.dump(record, f, indent=1)
    print("parameters %d, multiply-adds per character %.2f M, mix %s" % (params, macs / 1e6, mix), flush=True)

    stream = D.Stream(a.data, a.batch, a.seed, mix, warm=a.warm, aug=aug, aug_p=a.aug,
                      aug_sources=[s for s in a.aug_sources.split(",") if s], start=step0,
                      unipen_cats=cats or None, joined=a.joined, donated=donated_writers(a), chars=chars,
                      unipen_chars=unipen_chars)
    loader = torch.utils.data.DataLoader(stream, batch_size=None, num_workers=a.workers,
                                         prefetch_factor=8 if a.workers else None, persistent_workers=a.workers > 0)
    ctc = torch.nn.CTCLoss(blank=0, zero_infinity=True)
    log = open(os.path.join(out, "log.jsonl"), "a")
    net_params = list(net.parameters())
    ema_params = list(ema.parameters()) if ema is not None else []
    t0, run_loss, run_norm, counted, skipped, units = time.time(), 0.0, 0.0, 0, 0, done_units
    step, waited, since, ready = step0, 0.0, time.time(), time.time()
    for x, n, y, yn in loader:
        waited += time.time() - ready
        lr, beta1 = lr_at(step, a), beta1_at(step, a)
        for group in opt.param_groups:
            group["lr"], group["betas"] = lr, (beta1, group["betas"][1])
        net.train()
        logp, frames = net(x.to(device), n.to(device))
        loss = ctc(logp.transpose(0, 1).cpu(), y, frames.cpu(), yn)
        opt.zero_grad(set_to_none=True)
        step += 1
        if not torch.isfinite(loss):
            skipped += 1
        else:
            loss.backward()
            norm = torch.nn.utils.clip_grad_norm_(net_params, a.clip if a.clip > 0 else float("inf"))
            opt.step()
            if ema is not None:
                d = min(a.ema, (1.0 + step) / (10.0 + step))
                with torch.no_grad():
                    torch._foreach_lerp_(ema_params, net_params, 1.0 - d)
            run_loss += loss.item()
            run_norm = run_norm + norm.detach()      # on the device: no wait for the GPU each step
            counted += 1
        units += len(n)
        if step % a.eval_every == 0 or step == a.steps:
            judged = ema if ema is not None else net
            row = dict(step=step, minutes=round(done_minutes + (time.time() - t0) / 60, 2), units=units, lr=round(lr, 6),
                       loss=round(run_loss / max(counted, 1), 4), grad_norm=round(float(run_norm) / max(counted, 1), 3),
                       data_wait=round(waited / max(time.time() - since, 1e-9), 3))
            if skipped:
                row["skipped"] = skipped
            for name, items in sets.items():
                c, e = evaluate(judged, items, device)
                row["cer_" + name], row["exact_" + name] = round(c, 4), round(e, 4)
            score = row["cer_" + select]
            if best is None or score < best:
                best, best_step = score, step
            row["best_" + select] = best
            row["best_step"] = best_step
            print(json.dumps(row), flush=True)
            log.write(json.dumps(row) + "\n")
            log.flush()
            run_loss, run_norm, counted, skipped, waited, since = 0.0, 0.0, 0, 0, 0.0, time.time()
            state = dict(cfg=net.cfg, state=judged.state_dict(), step=step, row=row, params=params,
                         macs_per_char=macs, averaged=ema is not None)
            if best_step == step:
                torch.save(state, os.path.join(out, "best.pt"))
            torch.save(dict(state, raw=net.state_dict(), opt=opt.state_dict(), best=best, best_step=best_step),
                       os.path.join(out, "last.pt"))
        if step >= a.steps:
            break
        ready = time.time()
    print("best %s %.4f at step %d" % (select, best, best_step), flush=True)


if __name__ == "__main__":
    main()
