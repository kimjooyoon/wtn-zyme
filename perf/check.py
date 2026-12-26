from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, "bindings")
from zyme import Channel

if not __debug__:
    raise SystemExit(2)

ZYME = os.environ["ZYME"]
N = 16384
SEED = 37253


def events(k, size, seed):
    def slot(i):
        return (i * 40503 + seed) % 65536

    for i in range(size):
        n = 10 + (i + seed) * 1117 % 127
        if k == 0:
            yield [2 + i % 2, slot(i), 0, n]
        else:
            q = i // 8
            a, b = slot(q * 2), slot(q * 2 + 1)
            yield [[2, a, 0, n + 500], [3, a, 0, 21], [5, a, q, n + 42], [1, a, q, 0],
                   [6, a, q, 0], [7, a, b, n + 2], [4, a, 0, n], [0, b, 0, 0]][i % 8]


def measure(k, backend, kind="time", dump=False):
    data = subprocess.check_output([f"target/zyme-{kind}", str(k), str(backend), str(N),
                                    str(SEED), str(int(dump))])
    return data if dump else json.loads(data)


def pack(row):
    return struct.pack(f"<{len(row)}Q", *row)


def verify(k, execution, original, c):
    rows = list(events(k, N, SEED))
    ans = c(40, *execution, rows)
    data = b"".join(pack(r) for _, _, r in ans[5])
    assert original == data and ans[3:5] == [N, N]
    assert all((i, e) == (j, rows[j]) for j, (i, e, _) in enumerate(ans[5]))
    expected = b"".join(pack([i, *e, *r]) for i, e, r in ans[5])
    expected += pack([2**64 - 1, N, N, 0, len(ans[2]), *ans[2]])
    raw = b"".join(map(pack, rows))
    with TemporaryDirectory() as d:
        path = Path(d, "0")
        path.write_text(json.dumps(execution))
        cmd = [ZYME, "13", path]
        assert subprocess.check_output(cmd, input=raw) == expected
        failure = subprocess.run(cmd, input=raw[:33], capture_output=True)
        assert failure.returncode != 0 and json.loads(failure.stderr) == [9, 1]


def bench(k, c):
    spec = json.loads(Path(f"streams/{k}.json").read_bytes())
    _, key, package, chosen, trace, _ = c(42, spec, list(events(k, N, 43)), 0)
    assert trace[4] == []
    execution = [key, package, chosen]
    backend = chosen + 1
    original = measure(k, 0, dump=True)
    assert original == measure(k, backend, dump=True)
    verify(k, execution, original, c)
    samples = [[], []]
    for j in range(5):
        for i in (j % 2, 1 - j % 2):
            sample = measure(k, i * backend)
            samples[i].append(sample)
    heaps = [measure(k, b, "meter") for b in [0, backend]]
    assert len({r[3] for r in samples[0] + samples[1] + heaps}) == 1
    pairs = [
        [median(r[0] for r in rows) for rows in samples],
        [median(r[0] + r[4] for r in rows) for rows in samples],
        [r[1] for r in heaps],
        [r[5] for r in heaps],
        [median(r[2] for r in rows) for rows in samples],
    ]
    assert all(min(values) > 0 for values in pairs)
    ratios = [[a, b, a / b, a >= 1000 * b] for a, b in pairs]
    return [k, N, SEED, sha256(original).hexdigest(), execution, trace, ratios, samples, heaps]


with Channel(ZYME) as chan:
    print(json.dumps([5, [bench(k, chan) for k in range(2)]], separators=(",", ":")))
