import hashlib
import json
import os
from pathlib import Path
import statistics
import struct
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "bindings"))
from zyme import Channel

z = os.environ.get("ZYME", "target/release/wtn-zyme")
workflow = Path(".github/workflows/0.yml")


def encode(v):
    return json.dumps(v, separators=(",", ":"), sort_keys=True, ensure_ascii=False).encode()


def read(k):
    return json.loads(Path(f"ci/{k}.json").read_bytes())


def generate(c):
    script = [[19, read(0)], [30, {"0": [0, 1]}, [1, 25]]]
    _, digest, rows = c(31, script)
    assert c(32, script, digest) == [32, digest, 2]
    op, jobs, key, doc = rows[1][4]
    assert op == 30 and len(jobs) == 3
    data = encode(doc)
    assert hashlib.sha256(data).hexdigest() == key
    return data + b"\n", [script, digest, rows]


def verify(c):
    data, evidence = generate(c)
    assert workflow.read_bytes() == data
    chain = read(2)
    _, digest, rows = c(31, chain)
    assert c(32, chain, digest) == [32, digest, len(rows)]
    replies = [row[4] for row in rows]
    assert replies[0][1][0][2] == [0, [0, 8]] and replies[0][1][1][2] is None
    assert replies[6][2] == [[5], [0], [9], [7]]
    assert replies[9][-1] == [-1, 7, 2]
    wasm = subprocess.check_output([z, "12"], input=bytes(replies[4][1]))
    assert wasm == bytes(replies[8][1])
    return [evidence, [chain, digest, rows]]


def timing(c):
    root = Path(z).parent / "examples"
    programs = ["bench", "kernel", "throughput"]
    measurements = [[json.loads(line) for line in subprocess.check_output([root / p]).splitlines()]
                    for p in programs]
    gate = c(19, read(1))[1]
    medians = []
    for i, n, total, trials in measurements[2]:
        times = [int(statistics.median(x)) for x in zip(*trials)]
        trace = c(34, gate, times, [])
        assert n == 524288 and total == [75644, 177339, 15329083][i]
        medians.append([i, n, times, trace])
    fmt = "<" + "Q" * 256
    raw = struct.pack(fmt, *range(256)) * 4096
    expected = struct.pack(fmt, *(max(10, min(20, v)) for v in range(256))) * 4096
    samples = []
    with tempfile.TemporaryDirectory() as d:
        src = Path(d) / "0"
        src.write_bytes(bytes([10, 0, 138, 37, 148, 36, 48]))
        for _ in range(5):
            t = time.perf_counter_ns()
            out = subprocess.check_output([z, "2", src], input=raw)
            samples.append(time.perf_counter_ns() - t)
            assert out == expected
    ok = medians[0][3][-1] == [1, [[5, True]]]
    return [ok, measurements, medians, [len(raw)//8, samples]]


if __name__ == "__main__":
    if not __debug__:
        sys.exit(2)
    with Channel(z) as agent:
        mode = int(sys.argv[1])
        if mode == 0:
            sys.stdout.buffer.write(generate(agent)[0])
        elif mode in (1, 2):
            result = verify(agent) if mode == 1 else timing(agent)
            sys.stdout.buffer.write(encode(result) + b"\n")
            if mode == 2 and not result[0]:
                sys.exit(1)
        else:
            sys.exit(2)
