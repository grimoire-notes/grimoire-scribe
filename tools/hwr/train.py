"""Train the recognizer on synthetic and real ink (issue #404).

    train.py --data DIR --run NAME [--steps 5000] [--batch 256] [--workers 10] [--device mps]
             [--real 0.3] [--warm 1500] [--unipen 0.3 [--unipen-cats cursive,text]] [--select unipen]

Each report measures the training fonts and the held-out fonts, both on held-out text; (when the
UJI set was fetched) words set in the characters of its 20 test writers; and (when unipen.py
--build has run) UNIPEN's validation writers' joined writing, every cursive word and line of text.

--unipen SHARE draws that share of the training units from UNIPEN's training writers (unipen.py),
lines of up to 48 characters as the synthetic text is.

Writes DIR/runs/NAME/: log.jsonl (one line per report), last.pt and best.pt (the weights with the
lowest character error rate on the held-out fonts, or with --select unipen on UNIPEN's validation
writers). Nothing is written inside the repository.
"""

import argparse
import json
import os
import time

import torch

import data as D
import model as M
import text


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
    net.train()
    return errs / chars, exact / len(items)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--run", required=True)
    ap.add_argument("--steps", type=int, default=5000)
    ap.add_argument("--batch", type=int, default=256)
    ap.add_argument("--workers", type=int, default=10)
    ap.add_argument("--device", default="cpu")
    ap.add_argument("--lr", type=float, default=3e-3)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--report", type=int, default=500)
    ap.add_argument("--test", type=int, default=2000)
    ap.add_argument("--warm", type=int, default=0, help="steps over which the longest unit grows to full length")
    ap.add_argument("--real", type=float, default=0.0, help="share of units set in real separately written characters (uji.py)")
    ap.add_argument("--unipen", type=float, default=0.0, help="share of units of real handwriting from UNIPEN's training writers")
    ap.add_argument("--unipen-cats", default="", help="the UNIPEN categories to train on, comma separated (default all)")
    ap.add_argument("--select", default="held", choices=("held", "unipen"),
                    help="what best.pt is chosen by: the held-out fonts, or UNIPEN's validation writers")
    for k, v in M.DEFAULTS.items():
        if k not in ("n_features", "n_out"):
            ap.add_argument("--" + k, type=type(v), default=v)
    a = ap.parse_args()

    out = os.path.join(a.data, "runs", a.run)
    os.makedirs(out, exist_ok=True)
    torch.manual_seed(a.seed)
    device = torch.device(a.device)
    cfg = {k: getattr(a, k) for k in M.DEFAULTS if hasattr(a, k)}
    net = M.Recognizer(**cfg).to(device)
    params = sum(p.numel() for p in net.parameters())
    print("parameters: %d" % params, flush=True)

    seen = D.test_set(a.data, False, a.test, 1001)
    held = D.test_set(a.data, True, a.test, 1002)
    real = None
    if os.path.exists(os.path.join(a.data, "uji", "ujipenchars2.txt")):
        import uji
        real = uji.units(a.data, a.test, 2001)
    import unipen
    upen = None
    if os.path.exists(os.path.join(a.data, "unipen", "units", "meta.json")):
        import features
        upen = [(features.features(s), t) for s, t, _ in unipen.sample(a.data, "val", unipen.JOINED)]
    elif a.select == "unipen" or a.unipen > 0.0:
        raise SystemExit("no UNIPEN units: run unipen.py --data DATA --build first")
    cats = tuple(a.unipen_cats.split(",")) if a.unipen_cats else None
    if cats and not set(cats) <= set(unipen.CATS):
        raise SystemExit("--unipen-cats: not categories of unipen.py: %s" % ",".join(sorted(set(cats) - set(unipen.CATS))))
    loader = torch.utils.data.DataLoader(D.Stream(a.data, a.batch, a.seed, warm=a.warm, real=a.real,
                                                  unipen=a.unipen, unipen_cats=cats), batch_size=None,
                                         num_workers=a.workers, prefetch_factor=8 if a.workers else None,
                                         persistent_workers=a.workers > 0)
    opt = torch.optim.AdamW(net.parameters(), lr=a.lr, weight_decay=1e-4)
    sched = torch.optim.lr_scheduler.OneCycleLR(opt, max_lr=a.lr, total_steps=a.steps, pct_start=0.05)
    ctc = torch.nn.CTCLoss(blank=0, zero_infinity=True)
    log = open(os.path.join(out, "log.jsonl"), "a")
    best, t0, run_loss, units = 1e9, time.time(), 0.0, 0
    for step, (x, n, y, yn) in enumerate(loader, 1):
        logp, frames = net(x.to(device), n.to(device))
        loss = ctc(logp.transpose(0, 1).cpu(), y, frames.cpu(), yn)
        opt.zero_grad(set_to_none=True)
        loss.backward()
        torch.nn.utils.clip_grad_norm_(net.parameters(), 5.0)
        opt.step()
        sched.step()
        run_loss += loss.item()
        units += len(n)
        if step % a.report == 0 or step == a.steps:
            cs, es = evaluate(net, seen, device)
            ch, eh = evaluate(net, held, device)
            row = dict(step=step, minutes=round((time.time() - t0) / 60, 2), units=units,
                       loss=round(run_loss / a.report, 4), cer_seen_fonts=round(cs, 4), exact_seen_fonts=round(es, 4),
                       cer_held_fonts=round(ch, 4), exact_held_fonts=round(eh, 4))
            if real:
                cr, er = evaluate(net, real, device)
                row.update(cer_real_chars=round(cr, 4), exact_real_chars=round(er, 4))
            if upen:
                cu, eu = evaluate(net, upen, device)
                row.update(cer_unipen_val=round(cu, 4), exact_unipen_val=round(eu, 4))
            print(json.dumps(row), flush=True)
            log.write(json.dumps(row) + "\n")
            log.flush()
            run_loss = 0.0
            state = dict(cfg=net.cfg, state=net.state_dict(), step=step, row=row, params=params)
            torch.save(state, os.path.join(out, "last.pt"))
            score = row["cer_unipen_val"] if a.select == "unipen" else ch
            if score < best:
                best = score
                torch.save(state, os.path.join(out, "best.pt"))
        if step >= a.steps:
            break


if __name__ == "__main__":
    main()
