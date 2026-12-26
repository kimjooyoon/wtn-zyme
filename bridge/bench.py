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


def peak(args, packet, env):
    opts = ["-l"] if sys.platform == "darwin" else ["-f", "%M"]
    proc = subprocess.run(["/usr/bin/time", *opts, *args], input=packet, env=env, capture_output=True, check=True)
    if sys.platform == "darwin":
        return int(next(line.split()[0] for line in proc.stderr.splitlines() if b"maximum resident set size" in line))
    return int(proc.stderr.splitlines()[-1]) * 1024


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
    timings = {}
    peaks = {}
    for trial in range(repeats):
        with TemporaryDirectory() as d:
            root = Path(d)
            directories = {name: root / name for name in ("wtn", "bridge", "compiled", "block")}
            for path in directories.values():
                path.mkdir()
            tasks = [
                ("wtn.add", [WTN, directories["wtn"], "add", "-"], data),
                ("bridge.3", argv(directories["bridge"]), add),
                ("bridge.3.kernel", argv(directories["compiled"]), compiled),
                ("bridge.4", compact(directories["block"]), stream),
                ("zyme.38", [ZYME, "0"], pure),
                ("wtn.snapshot", [WTN, directories["wtn"], "snapshot", "-"], text),
                ("bridge.0", argv(directories["bridge"], None), read),
                ("bridge.5", [BRIDGE,"5",directories["block"]], ids),
            ]
            j = trial % 5
            reads = tasks[5:]
            if trial % 2:
                reads.reverse()
            tasks = tasks[j:5] + tasks[:j] + reads
            env = environment(root)
            out = {key: measure(timings, key, args, packet, env) for key, args, packet in tasks}
            assert all(ledger(path).read_bytes() == data for path in directories.values())
            for path in directories.values():
                ledger(path).unlink()
            for key, args, packet in tasks:
                peaks.setdefault(key, []).append(peak(args, packet, env))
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
            snapshots = out["wtn.snapshot"].splitlines()
            assert len(snapshots) == n
            for query, line, row in zip(queries, snapshots, answers[-1]):
                result = json.loads(line)
                assert result["who"] == f"a{query[1]}" and row[0:3] == [1, *balance(result)]
    return {
        "n": n,
        "repeats": repeats,
        "bytes": len(data),
        "wtn": WTN,
        "zyme": ZYME,
        "cold_ns": {key: int(median(v)) for key, v in timings.items()},
        "samples_ns": timings,
        "peak_rss_bytes": {key: int(median(v)) for key, v in peaks.items()},
        "samples_rss": peaks,
    }


if __name__ == "__main__":
    args = sys.argv[1:]
    size = int(args[0]) if args else 4096
    count = int(args[1]) if len(args) > 1 else 5
    if not (len(args) <= 2 and 1 <= size <= 65536 and 1 <= count <= 31):
        raise SystemExit(2)
    print(json.dumps(run(size, count), separators=(",", ":")))
