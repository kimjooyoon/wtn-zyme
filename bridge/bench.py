from common import (
    BRIDGE, EMPTY, WTN, ZYME, balances, block, compact, argv, balance, commands, encode, environment, ledger, program, split, statements,
)
from hashlib import sha256
from struct import pack, unpack
import json
from pathlib import Path
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns
from selector import select
import tape
import matched
import held
sys.path.insert(0, "bindings")
from zyme import Channel


def workload(n):
    events = []
    for i in range((n + 5) // 6):
        a = i % 64
        events.extend([
            [2, a, 0, 100],
            [3, a, 0, 3],
            [5, a, i, 50],
            [6, a, i, 0],
            [7, a, (a + 1) % 64, 21],
            [4, a, 0, 10],
        ])
    return events[:n]


def measure(timings, key, args, packet, env):
    start = perf_counter_ns()
    response = subprocess.check_output(args, input=packet, env=env)
    timings.setdefault(key, []).append(perf_counter_ns() - start)
    return response


def peak(args, packet, env, expected):
    opts = ["-l"] if sys.platform == "darwin" else ["-f", "%M"]
    proc = subprocess.run(["/usr/bin/time", *opts, *args], input=packet, env=env, capture_output=True, check=True)
    assert proc.stdout == expected
    if sys.platform == "darwin":
        return int(next(line.split()[0] for line in proc.stderr.splitlines() if b"maximum resident set size" in line))
    return int(proc.stderr.splitlines()[-1]) * 1024


def held_run(n, repeats, c):
    size = min(n, 32768)
    actors = list(range(min(size, 16)))
    counts = [len(range(i, size, len(actors))) for i in actors]
    events, model, index = held.history(actors, counts, 87)
    pages = held.walk(index)
    queries = [pages[(i * 31) % len(pages)] for i in range(min(size, 384))]
    request = held.wire(queries)
    answer = held.expected(events, model, queries)
    ns, rss = {}, {}
    with TemporaryDirectory() as d:
        root = Path(d)
        history = held.setup(root, events)
        env = environment(root)
        jobs = [("wtn.snapshot", [WTN, root, "snapshot", "-"]),
                ("bridge.71", matched.read(71, root)), ("bridge.73", matched.read(73, root))]
        for _, args in jobs:
            assert subprocess.check_output(args, input=request, env=env) == answer
        for run in range(repeats):
            start = run % 3
            order = jobs[start:] + jobs[:start]
            for key, args in order:
                assert measure(ns, key, args, request, env) == answer
            for key, args in reversed(order):
                rss.setdefault(key, []).append(peak(args, request, env, answer))
            assert ledger(root).read_bytes() == history
    report = dict(repeats=repeats, samples_ns=ns, samples_rss=rss,
                  train=[len(events), len(queries), matched.digest(history, request, answer)])
    decision, = select(c, report, [71])
    report["route"] = decision
    events, model, index = held.history([65535, 63, 0, 64, 128, 2049], [0, 1, 50, 51, 109, 711], 65535)
    queries = held.walk(index) + [[128, 0], [2049, 4], [65535, 65535], [64, 1], [64, 11]]
    request, answer = held.wire(queries), held.expected(events, model, queries)
    with TemporaryDirectory() as d:
        root = Path(d)
        history = held.setup(root, events)
        for argv in ([WTN, root, "snapshot", "-"], matched.read(decision[0], root)):
            assert subprocess.check_output(argv, input=request, env=environment(root)) == answer
            assert ledger(root).read_bytes() == history
    report["holdout"] = [len(events), len(queries), matched.digest(history, request, answer)]
    return report


def run(n, repeats):
    events = workload(n)
    queries = [[0, i % 64, 0, 0] for i in range(n)]
    data = commands(statements(events))
    revision = list(sha256(data).digest())
    add = encode([3, EMPTY, events])
    code = program()
    compiled = encode([3, EMPTY, code, split(events)])
    stream = block(events, code)
    ids = balances(queries)
    pure = encode([38, events])
    text = commands(f"balance a{who}" for _, who, _, _ in queries)
    read = encode([0, queries])
    payload = tape.body(events)
    wire = bytes([3]) + bytes(EMPTY) + payload
    lookups = bytes([0]) + tape.body(queries)
    timings = {}
    peaks = {}
    for trial in range(repeats):
        with TemporaryDirectory() as d:
            root = Path(d)
            directories = {name: root / name for name in ("wtn", "bridge", "compiled", "block", "project", "packed", "70", "72")}
            for path in directories.values():
                path.mkdir()
            tasks = [
                ("wtn.add", [WTN, directories["wtn"], "add", "-"], data),
                ("bridge.3", argv(directories["bridge"]), add),
                ("bridge.3.kernel", argv(directories["compiled"]), compiled),
                ("bridge.4", compact(directories["block"]), stream),
                ("bridge.6", compact(directories["project"], project=True), stream),
                ("zyme.38", [ZYME, "0"], pure),
                ("zyme.69", [ZYME], tape.simulate(payload)),
                ("bridge.69.3", tape.command(directories["packed"]), wire),
                ("bridge.70", matched.add(70, directories["70"]), data),
                ("bridge.72", matched.add(72, directories["72"]), data),
            ]
            reads = [
                ("wtn.snapshot", [WTN, directories["wtn"], "snapshot", "-"], text),
                ("bridge.71", matched.read(71, directories["70"]), text),
                ("bridge.73", matched.read(73, directories["72"]), text),
                ("bridge.0", argv(directories["bridge"], None), read),
                ("bridge.5", [BRIDGE,"5",directories["block"]], ids),
                ("bridge.7", [BRIDGE, "7", directories["project"]], ids),
                ("bridge.69.0", tape.command(directories["packed"], ()), lookups),
            ]
            j = (trial * 3) % len(tasks)
            k = (trial * 3) % len(reads)
            if trial % 2:
                reads.reverse()
            tasks = tasks[j:] + tasks[:j] + reads[k:] + reads[:k]
            env = environment(root)
            out = {key: measure(timings, key, args, packet, env) for key, args, packet in tasks}
            assert out["bridge.70"] == out["bridge.72"] == out["wtn.add"]
            assert out["bridge.71"] == out["bridge.73"] == out["wtn.snapshot"]
            assert all(ledger(path).read_bytes() == data for path in directories.values())
            for path in directories.values():
                ledger(path).unlink()
            for key, args, packet in tasks:
                peaks.setdefault(key, []).append(peak(args, packet, env, out[key]))
            assert json.loads(out["wtn.add"]) == {"added": n}
            assert all(ledger(path).read_bytes() == data for path in directories.values())
            model = json.loads(out["zyme.38"])
            assert model[0] == 38 and len(model[1]) == n and all(r[0] == 1 for r in model[1])
            native = json.loads(out["bridge.3"])
            assert native[:2] == [3, revision] and native[5:] == [n, model[1]]
            assert native == json.loads(out["bridge.3.kernel"])
            answers = json.loads(out["bridge.0"])
            assert answers[:2] == [0, revision] and len(answers[-1]) == n
            assert out["bridge.4"][:32] == bytes(revision)
            assert list(unpack("<4Q", out["bridge.4"][32:])) == native[2:6]
            assert out["bridge.5"] == bytes(revision) + b"".join(pack("<2Q", *r[1:3]) for r in answers[-1])
            assert out["bridge.6"] == out["bridge.4"]
            assert out["bridge.7"] == out["bridge.5"]
            receipts = tape.output(model[1])
            assert out["zyme.69"] == tape.simulated(receipts)
            assert out["bridge.69.3"] == out["bridge.6"] + receipts
            assert out["bridge.69.0"] == bytes(revision) + bytes(32) + tape.output(answers[-1])
            snapshots = out["wtn.snapshot"].splitlines()
            assert len(snapshots) == n
            for query, line, row in zip(queries, snapshots, answers[-1]):
                result = json.loads(line)
                assert result["who"] == f"a{query[1]}" and row[0:3] == [1, *balance(result)]
    report = {
        "n": n,
        "repeats": repeats,
        "bytes": len(data),
        "tape": [69,2047,len(wire),len(lookups),len(receipts),sha256(receipts).hexdigest()],
        "wtn": WTN,
        "zyme": ZYME,
        "cold_ns": {key: int(median(v)) for key, v in timings.items()},
        "samples_ns": timings,
        "peak_rss_bytes": {key: int(median(v)) for key, v in peaks.items()},
        "samples_rss": peaks,
        "matched": [matched.digest(data, out["wtn.add"], text, out["wtn.snapshot"])],
    }

    with Channel(ZYME) as c:
        report["route"] = select(c, report)
        report["held"] = held_run(n, repeats, c)
    write, read, add_mode, read_mode = (r[0] for r in report["route"])
    with TemporaryDirectory() as d:
        root = Path(d)
        reference, winner = root / "reference", root / "winner"
        reference.mkdir()
        winner.mkdir()
        check = [[2, 65535, 0, 17], [3, 65535, 0, 33], [7, 65535, 0, 40], *workload(1025)]
        expected = commands(statements(check))
        receipt = subprocess.check_output([WTN, reference, "add", "-"], input=expected, env=environment(root))
        assert json.loads(receipt) == {"added": len(check)}
        response = subprocess.check_output(compact(winner, project=write == 6), input=block(check, code))
        assert ledger(winner).read_bytes() == ledger(reference).read_bytes() == expected
        assert sha256(expected).digest() == response[:32]
        actors = [65535, 65534, *range(64)]
        asks = commands(f"balance a{a}" for a in actors)
        snap = subprocess.check_output([WTN, reference, "snapshot", "-"], input=asks, env=environment(root))
        reply = subprocess.check_output([BRIDGE, str(read), winner], input=balances([[0, i] for i in actors]))
        assert reply == response[:32] + b"".join(pack("<2Q", *balance(json.loads(r))) for r in snap.splitlines())
        report["holdout"] = [len(check), len(actors), sha256(expected).hexdigest(), sha256(reply).hexdigest()]
        selected = root / "matched"
        selected.mkdir()
        assert subprocess.check_output(matched.add(add_mode, selected), input=expected, env=environment(root)) == receipt
        assert ledger(selected).read_bytes() == expected
        assert subprocess.check_output(matched.read(read_mode, selected), input=asks, env=environment(root)) == snap
        assert ledger(selected).read_bytes() == expected
        report["matched"].append(matched.digest(expected, receipt, asks, snap))
    return report


if __name__ == "__main__":
    args = sys.argv[1:]
    size = int(args[0]) if args else 4096
    count = int(args[1]) if len(args) > 1 else 5
    if not (len(args) <= 2 and 1 <= size <= 65536 and 1 <= count <= 31):
        raise SystemExit(2)
    print(json.dumps(run(size, count), separators=(",", ":")))
