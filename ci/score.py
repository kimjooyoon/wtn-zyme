from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
import sys

sys.path.insert(0, "bindings")
from zyme import Channel

if not __debug__:
    raise SystemExit(2)


def read(d, i):
    return json.loads(Path(d, f"{i}.json").read_bytes())


def verify(c, root):
    gate = c(19, read("ci", 4))[1]
    scores = []
    plans = []

    def assess(work, metric, a, b, target=1000):
        assert all(type(i) is int and i > 0 for i in [a, b])
        report = c(34, gate, [a, b, target], [])
        ok = a >= b * target
        assert report[3] == [1, [[5, ok]]]
        scores.append([work, metric, a, b, target, ok, report])

    raw = read(root, 8)
    assert raw["n"] == 4096 and raw["repeats"] == 5
    for work, baseline, new in [(2, "wtn.add", "bridge.3.kernel"), (3, "wtn.snapshot", "bridge.0"),
                                (5, "wtn.add", "bridge.4"), (6, "wtn.snapshot", "bridge.5")]:
        for metric, key in [(1, "samples_ns"), (4, "samples_rss")]:
            assess(work, metric, *(median(raw[key][k]) for k in [baseline, new]))
    version, perf = read(root, 9)
    assert version == 5 and len(perf) == 2
    for index, (k, n, seed, digest, plan, trace, pairs, samples, heaps) in enumerate(perf):
        assert index == k and n == 16384 and seed == 37253 and len(digest) == 64
        assert len(pairs) == 5 and trace[4] == [] and trace[0] == 0
        assert min((ns * mem, ns, mem, i) for i, mem, _, ns in trace[3])[-1] == plan[2]
        assert all(median(xs) == ns for _, _, xs, ns in trace[3])
        assert all(len(x) == 5 for x in samples)
        assert len({r[3] for r in samples[0] + samples[1] + heaps}) == 1
        assert c(40, *plan, [[2, 1, 0, 10]])[2][0] == 1
        plans.append(plan)
        checks = [[median(r[0] for r in xs) for xs in samples],
                  [median(r[0] + r[4] for r in xs) for xs in samples],
                  [x[1] for x in heaps], [x[5] for x in heaps],
                  [median(r[2] for r in xs) for xs in samples]]
        for metric, (a, b, ratio, goal) in enumerate(pairs):
            assert [a, b] == checks[metric] and a / b == ratio and goal == (a >= 1000 * b)
            assess(k, metric, a, b)
    n, a, b, ratio, goal, *rest = read(root, 10)
    assert n == 256 and a / b == ratio and goal == (a >= 100 * b)
    assess(4, 5, a, b, 100)
    assert read(root, 11)[1] == 19
    files = [sha256(Path(root, f"{i}.json").read_bytes()).hexdigest() for i in range(7, 12)]
    return [5, all(r[5] for r in scores), files, scores, plans]


with Channel(os.environ.get("ZYME", "target/release/wtn-zyme")) as channel:
    print(json.dumps(verify(channel, sys.argv[1]), separators=(",", ":")))
