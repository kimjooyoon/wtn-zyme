from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
import sys

sys.path.insert(0, "bindings")
from zyme import Channel
sys.path.insert(0, "bridge")
from selector import select

if not __debug__:
    raise SystemExit(2)


def read(d, i):
    return json.loads(Path(d, f"{i}.json").read_bytes())


def rss_floor(c, root, scores):
    cpu = read(root, 21)
    assert len(cpu) == 7 and cpu[0] == 1 and cpu[1] in ("aarch64-apple-darwin", "aarch64-unknown-linux-gnu")
    page = cpu[6]
    assert type(page) is int and page in (4096, 16384, 65536)
    view = c(56, ["show", "rss_floor"], 512)[1]["data"]
    assert view[0][1] == "rss_floor" and view[1]["link"] == [19, read("ci", 7)]
    code = c(*view[1]["link"])[1]
    rows = []
    for work, metric, baseline, candidate, target, achieved, _ in scores:
        if metric != 4:
            continue
        assert baseline >= page and candidate >= page
        assert baseline % page == candidate % page == 0
        result = c(34, code, [baseline, page, target], [])[3]
        budget, upper = baseline // target, baseline // page
        fits = budget >= page
        assert result == [1, [[0, budget], [0, upper], [5, fits]]]
        assert fits == (upper >= target) and (fits or not achieved)
        rows.append([work, budget, upper, fits])
    return [page, sha256(Path(root, "21.json").read_bytes()).hexdigest(), code, rows]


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
    assert raw["route"] == select(c, raw) and raw["holdout"][:2] == [1028, 66]
    assert raw["tape"][:5] == [69,2047,35+9*4096,3+9*4096,52*4096]
    bridge = read(root, 7)
    assert bridge["tape"][:5] == [17,11,3,155,884]
    schema = json.loads(Path("perf/protocol.json").read_bytes())
    matched = schema["matched"]
    assert bridge["matched"] == matched["expected"]
    assert raw["matched"] == matched["witness"]
    assert raw["holdout"][2] == raw["matched"][1][0][1]
    spec = schema["held"]
    held = raw["held"]
    assert bridge["held"] == spec["check"]
    assert held["train"] == spec["train"] and held["holdout"] == spec["holdout"]
    assert held["repeats"] == raw["repeats"]
    assert [held["route"]] == select(c, held, [71])
    for metric, key in [(1, "samples_ns"), (4, "samples_rss")]:
        base = held[key]["wtn.snapshot"]
        assert len(base) == held["repeats"] and all(type(x) is int and x > 0 for x in base)
        for work, mode in [(25, 71), (26, 73)]:
            assess(work, metric, median(base), median(held[key][f"bridge.{mode}"]))
    for work, baseline, new in [(2, "wtn.add", "bridge.3.kernel"), (3, "wtn.snapshot", "bridge.0"),
                                (5, "wtn.add", "bridge.4"), (6, "wtn.snapshot", "bridge.5"),
                                (7, "wtn.add", "bridge.6"), (8, "wtn.snapshot", "bridge.7"),
                                (19, "wtn.add", "bridge.69.3"), (20, "wtn.snapshot", "bridge.69.0"),
                                (21, "wtn.add", "bridge.70"), (22, "wtn.snapshot", "bridge.71"),
                                (23, "wtn.add", "bridge.72"), (24, "wtn.snapshot", "bridge.73")]:
        for metric, key in [(1, "samples_ns"), (4, "samples_rss")]:
            for k in [baseline, new]:
                values = raw[key][k]
                assert len(values) == raw["repeats"] and all(type(i) is int and i > 0 for i in values)
                assert median(values) == raw["cold_ns" if metric == 1 else "peak_rss_bytes"][k]
            assess(work, metric, *(median(raw[key][k]) for k in [baseline, new]))
    version, perf, inputs = read(root, 9)
    method = schema["method"]
    assert version == schema["native"][0] == 6 and inputs == schema["native_inputs"]
    assert len(perf) == len(method["n"]) == len(method["streams"]) == len(method["work"]) == 6
    assert len(schema["native_witness"]) == len(set(inputs)) == len(inputs) == 6
    assert perf[4][3] == perf[5][3] and perf[4][5][2] != perf[5][5][2]
    assert method["training_seed"] != method["holdout_seed"]
    for index, (k, n, seed, digest, plan, trace, ratios, samples, heaps, encoded) in enumerate(perf):
        assert type(k) is int and index == k and n == method["n"][k] and seed == method["holdout_seed"]
        spec = read("streams", method["streams"][k])
        _, key, package, graph = c(39, spec)
        assert plan[:2] == [key, package] and type(plan[2]) is int
        assert len(trace) == 6 and trace[1] == n * 3 // 4
        assert [row[0] for row in trace[3]] == graph[3]
        assert len(trace[5]) == 2 and all(type(x) is int and x > 0 for x in trace[5])
        for variant, mem, durations, ns in trace[3]:
            assert type(variant) is int and len(durations) == 5
            assert all(type(x) is int and x > 0 for x in [mem, ns, *durations])
        assert len(samples) == len(heaps) == 3 and list(map(len, ratios)) == [5, 5] and trace[4] == [] and trace[0] == 0
        assert min((ns * mem, ns, mem, i) for i, mem, _, ns in trace[3])[-1] == plan[2]
        assert all(median(xs) == ns for _, _, xs, ns in trace[3])
        assert all(len(x) == 5 for x in samples)
        checksum = samples[0][0][3]
        assert [digest, trace[2], checksum] == schema["native_witness"][k]
        for i, (rows, meter) in enumerate(zip(samples, heaps)):
            for row in [*rows, meter]:
                assert len(row) == 7 and all(type(x) is int and x >= 0 for x in row)
                assert row[0] > 0 and row[2] > 0 and row[3] == checksum
                assert row[6] == meter[6] and (row[6] > 0) == (i > 0)
            assert meter[5] >= meter[1] > 0 and all(x[1] == x[5] == 0 for x in rows)
        assert heaps[1][6] == heaps[2][6]
        assert c(40, *plan, [[2, 1, 0, 10]])[2][0] == 1
        plans.append(plan)
        checks = [[median(r[0] for r in xs) for xs in samples],
                  [median(r[0] + r[4] for r in xs) for xs in samples],
                  [x[1] for x in heaps], [x[5] for x in heaps],
                  [median(r[2] for r in xs) for xs in samples]]
        assert c(50, spec, plan[2]) == [50, plan[0], plan[2], encoded]
        for mode, pairs in enumerate(ratios):
            for metric, (a, b, ratio, goal) in enumerate(pairs):
                assert a == checks[metric][0] and b == checks[metric][mode+1]
                assert a / b == ratio and goal == (a >= 1000 * b)
                assess(method["work"][k][mode], metric, a, b)
    n, a, b, ratio, goal, *rest = read(root, 10)
    assert n == 256 and a / b == ratio and goal == (a >= 100 * b)
    assess(4, 5, a, b, 100)
    assert read(root, 11)[1] == 19
    pin, activation, revision, steps, issued, audit = read(root, 14)
    assert pin == sha256(json.dumps(activation, separators=(",", ":")).encode()).hexdigest()
    assert steps == 1024 and len(revision) == 32 and audit["adds_up"] and issued == audit["issued"] == 24864
    equivalence = read(root, 16)
    assert equivalence["events"] == 19 and equivalence["forms"][1] == 28
    assert len(equivalence["totals"]) >= 4
    assert all(x >= y for x, y in zip(equivalence["totals"], [41, 32, 82, 1253]))
    boundaries = read(root, 17)
    assert boundaries["phases"] == 11
    histories = boundaries["runs"]
    assert [r[:4] for r in histories] == [[17,442,45,4], [45,1170,45,0], [1,26,45,0]]
    fixtures = Path("ecosystem/equivalence")
    final = json.loads((fixtures / "boundaries.json").read_bytes())["expected"]
    assert all(r[-2:] == final for r in histories)
    holdings = read(root, 18)
    assert len(set(holdings["proof"])) == 3 and all(len(x) == 64 for x in holdings["proof"])
    for work, scan, name, field, pages in [(15, equivalence["offers"], "offers", "cases", 105),
                                             (17, holdings, "holdings", "samples", 110)]:
        spec = json.loads((fixtures / (name + ".json")).read_bytes())
        assert scan[field] == spec["expected"] and c(19, spec["job"])[1] == scan["program"]
        metrics = scan["metrics"]
        for metric, key, n in [(1, "ns", 5), (4, "rss", 3)]:
            left, right = metrics[key + "_samples"]
            assert len(left) == len(right) == n
            a, b = median(left), median(right)
            assert metrics[key] == [a, b, 1000, a >= b * 1000]
            assess(work, metric, a, b)
        assert metrics["adaptive"] == [pages, 1, 100, True] and metrics["static"] == [1, 1, 100, False]
        assess(work, 5, *metrics["adaptive"][:2], 100)
        assess(work + 1, 5, *metrics["static"][:2], 100)
    assert len({(r[0], r[1]) for r in scores}) == len(scores)
    assert {r[0] for r in scores} == set(range(len(schema["work"])))
    files = [sha256(Path(root, f"{i}.json").read_bytes()).hexdigest() for i in [7, 8, 9, 10, 11, 14, 16, 17, 18]]
    return [5, all(r[5] for r in scores), files, scores, plans, raw["route"], pin,
            rss_floor(c, root, scores)]


with Channel(os.environ.get("ZYME", "target/release/wtn-zyme")) as channel:
    print(json.dumps(verify(channel, sys.argv[1]), separators=(",", ":")))
