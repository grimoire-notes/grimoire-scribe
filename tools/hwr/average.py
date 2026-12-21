"""The weight average of runs of one size (issue #404): a new run folder whose best.pt holds the
mean of the parts' best.pt weights, each part with its weight. The parts are meant to be stages
started from the same run's best.pt (`train.py --init`) on other data: r3-2ab, the average of two
such stages, reads joined writing as well as either ("Results" in README.md).

    average.py --data DATA --run NAME RUN[:WEIGHT] RUN[:WEIGHT] ...

The new folder's args.json is the first part's, with an "average" list naming each part, its
weight and its checkpoint's step; export.py follows each part to name the sources. A name that
exists is refused, as train.py refuses one.
"""
import argparse
import json
import os

import torch


def parse_part(text):
    run, _, weight = text.partition(":")
    return run, float(weight) if weight else 1.0


def average(data, name, parts):
    """Writes DATA/runs/NAME/best.pt and args.json from the parts [(run, weight)]; returns the
    parts' steps."""
    out = os.path.join(data, "runs", name)
    if os.path.exists(out):
        raise SystemExit("%s exists" % out)
    cks = [torch.load(os.path.join(data, "runs", run, "best.pt"), map_location="cpu") for run, _ in parts]
    sizes = lambda cfg: {k: v for k, v in cfg.items() if k != "dropout"}
    if any(sizes(ck["cfg"]) != sizes(cks[0]["cfg"]) for ck in cks):
        raise SystemExit("the parts differ in size: %s" % [ck["cfg"] for ck in cks])
    total = sum(w for _, w in parts)
    first = cks[0]["state"]
    state = {k: sum(ck["state"][k].float() * (w / total) for ck, (_, w) in zip(cks, parts)).to(first[k].dtype)
             for k in first}
    os.makedirs(out)
    torch.save(dict(cks[0], state=state, step=max(ck["step"] for ck in cks), row={}),
               os.path.join(out, "best.pt"))
    with open(os.path.join(data, "runs", parts[0][0], "args.json")) as f:
        args = json.load(f)
    args["average"] = [{"run": run, "weight": w, "step": ck["step"]} for (run, w), ck in zip(parts, cks)]
    with open(os.path.join(out, "args.json"), "w") as f:
        json.dump(args, f, indent=1)
    return [ck["step"] for ck in cks]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--data", required=True)
    ap.add_argument("--run", required=True, help="the new run's name")
    ap.add_argument("parts", nargs="+", help="RUN or RUN:WEIGHT, each run's best.pt (weight 1 if not given)")
    a = ap.parse_args()
    parts = [parse_part(p) for p in a.parts]
    steps = average(a.data, a.run, parts)
    print("%s: the average of %s" % (os.path.join(a.data, "runs", a.run), ", ".join(
        "%s (weight %g, step %d)" % (run, w, s) for (run, w), s in zip(parts, steps))))


if __name__ == "__main__":
    main()
