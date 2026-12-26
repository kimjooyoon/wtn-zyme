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
SCHEMA = json.loads(Path("perf/protocol.json").read_bytes())
METHOD = SCHEMA["method"]
SIZES = METHOD["n"]
SEED = METHOD["holdout_seed"]


def events(k, size, seed):
    def slot(i):
        v = (i * 40503 + seed) % 65536
        return ((v & 255) << 8) | (v >> 8) if k == 5 else v

    for i in range(size):
        amount = (i + seed) * 1117
        if k >= 4:
            amount ^= i * i + 17
        n = 10 + amount % 127
        if k == 0:
            yield [2 + i % 2, slot(i), 0, n]
        elif k == 3:
            q = i // 6
            a = (q + seed) % 64
            yield [[2, a, 0, 100], [3, a, 0, 3], [5, a, q, 50], [6, a, q, 0],
                   [7, a, (a + 1) % 64, 21], [4, a, 0, 10]][i % 6]
        else:
            q = i // 8
            a, b = slot(q * 2), slot(q * 2 + 1)
            yield [[2, a, 0, n + 500], [3, a, 0, 21], [5, a, q, n + 42], [1, a, q, 0],
                   [6, a, q, 0], [7, a, b, n + 2], [4, a, 0, n], [0, b, 0, 0]][i % 8]


def measure(k, backend, kind="time", dump=False, image=None):
    command = [f"target/zyme-{kind}", str(k), str(backend), str(SIZES[k]), str(SEED), str(int(dump))]
    data = subprocess.check_output(command + ([str(image)] if image else []))
    return data if dump else json.loads(data)


def pack(row):
    return struct.pack(f"<{len(row)}Q", *row)


def verify(k, execution, original, c, image):
    N = SIZES[k]
    rows = list(events(k, N, SEED))
    ans = c(40, *execution, rows)
    data = b"".join(pack(r) for _, _, r in ans[5])
    assert original == data and ans[3:5] == [N, N]
    assert all((i, e) == (j, rows[j]) for j, (i, e, _) in enumerate(ans[5]))
    expected = b"".join(pack([i, *e, *r]) for i, e, r in ans[5])
    expected += pack([2**64 - 1, N, N, 0, len(ans[2]), *ans[2]])
    raw = b"".join(map(pack, rows))
    assert measure(k, 0, dump=2) == raw
    stamp = sha256(raw).hexdigest()
    assert stamp == SCHEMA["native_inputs"][k]
    with TemporaryDirectory() as d:
        path = Path(d, "0")
        path.write_text(json.dumps(execution))
        cmd = [ZYME, "13", path]
        assert subprocess.check_output(cmd, input=raw) == expected
        assert subprocess.check_output([ZYME, "16", image], input=raw) == expected
        failure = subprocess.run(cmd, input=raw[:33], capture_output=True)
        assert failure.returncode != 0 and json.loads(failure.stderr) == [9, 1]
    return stamp


def bench(k, c, image):
    N = SIZES[k]
    source = METHOD["streams"][k]
    spec = json.loads(Path(f"streams/{source}.json").read_bytes())
    _, key, package, chosen, trace, _ = c(42, spec, list(events(k, N, METHOD["training_seed"])), 0)
    assert trace[4] == []
    execution = [key, package, chosen]
    backend = chosen + 1
    original = measure(k, 0, dump=True)
    assert original == measure(k, backend, dump=True)
    op, signature, mode, encoded = c(50, spec, chosen)
    assert [op, signature, mode] == [50, key, chosen]
    image.write_bytes(bytes(encoded))
    assert original == measure(k, backend, dump=True, image=image)
    stamp = verify(k, execution, original, c, image)
    samples = [[], [], []]
    paths = [None, None, image]
    engines = [0, backend, backend]
    for j in range(5):
        for i in [j % 3, (j+1) % 3, (j+2) % 3]:
            samples[i].append(measure(k, engines[i], image=paths[i]))
    heaps = [measure(k, b, "meter", image=path) for b, path in zip(engines, paths)]
    assert len({r[3] for r in sum(samples, []) + heaps}) == 1
    pairs = [
        [median(r[0] for r in rows) for rows in samples],
        [median(r[0] + r[4] for r in rows) for rows in samples],
        [r[1] for r in heaps],
        [r[5] for r in heaps],
        [median(r[2] for r in rows) for rows in samples],
    ]
    assert all(min(values) > 0 for values in pairs)
    ratios = [[[a, b, a / b, a >= 1000 * b] for a, *xs in pairs for b in [xs[i]]] for i in range(2)]
    return [k, N, SEED, sha256(original).hexdigest(), execution, trace, ratios, samples, heaps, encoded], stamp


with Channel(ZYME) as chan, TemporaryDirectory() as d:
    rows, stamps = zip(*(bench(k, chan, Path(d, str(k))) for k in range(len(SIZES))))
    print(json.dumps([6, rows, stamps], separators=(",", ":")))
