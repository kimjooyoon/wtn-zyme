import json
import subprocess
import sys
from contextlib import contextmanager
from pathlib import Path

LIMIT = 65536
CAP = 10**9
MAX = 2**64 - 1


def encode(x):
    return json.dumps(x, separators=(",", ":"))


@contextmanager
def channel(*args, variant=None):
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
        def ask(events):
            p.stdin.write(encode([38, events] if variant is None else [38, variant, events]) + "\n")
            p.stdin.flush()
            return json.loads(p.stdout.readline())

        try:
            yield ask
        finally:
            p.stdin.close()
        if p.wait():
            raise subprocess.CalledProcessError(p.returncode, args)


def examples():
    yield [[0, 0, 0, 0]]
    yield [[1, 65535, 65535, 0], [3, 65535, 0, 3], [2, 65535, 0, 99],
           [5, 65535, 65535, 102], [1, 1, 65535, 0], [6, 0, 65535, 0],
           [5, 1, 65535, 2], [6, 65535, 65535, 0], [6, 65535, 65535, 0],
           [5, 65535, 65535, 3], [1, 2, 65535, 0], [7, 65535, 0, 102],
           [4, 0, 0, 96], [4, 0, 0, 1], [0, 65535, 0, 0]]
    yield [[3, 0, 0, 100], [2, 0, 0, 7], [4, 0, 0, 8], [4, 0, 0, 7],
           [7, 0, 0, 20], [7, 0, 1, 99], [4, 1, 0, 1], [0, 1, 0, 0],
           [5, 1, 63, 95], [5, 1, 63, 94], [6, 1, 63, 0], [1, 0, 63, 0]]
    yield [[2, 64, 0, CAP], [3, 63, 0, CAP], [7, 63, 64, CAP], [5, 64, 64, CAP],
           [7, 64, 63, CAP], [6, 64, 64, 0], [4, 64, 0, CAP], [0, 63, 0, 0]]
    yield [[2, 1, 0, 123], [0, 1, 0, 0], [1, 1, 0, 0], [8, 1, 0, 0],
           [MAX, 1, 0, 0], [5, 1, MAX, 5], [6, 1, MAX, 0], [7, 1, 65536, 3],
           [2, MAX, 0, CAP], [3, 1, 0, MAX], [4, 1, 1, 1], [0, 1, 0, 0]]
    keys = [63, 0, 7, 31, 62, 1, 32, 40, 64, 65535]
    yield ([[2, k, 0, k % 64 + 1] for k in keys] +
           [[3, 63, 0, 32], [3, 64, 0, 1], [2, 1, 0, 5]] +
           [[2, 0, 0, CAP]] * 5 + [[7, 0, 64, 3], [4, 62, 0, 1], [4, 1, 0, CAP]] +
           [[0, k, 0, 0] for k in [0, 1, 62, 63, 64, 65535, 2]])
    for i, n in enumerate([2, 19, 20, 21, 39, 40, 41, CAP - 1, CAP]):
        w, a = 64 * i, 65535 - i
        f = (n + 19) // 20
        for free in sorted({0, max(0, f - 1), f, f + 1, n}):
            yield [[2, w, 0, n], [3, w, 0, free], [5, w, a, n], [1, a, a, 0],
                   [6, a, a, 0], [6, w, a, 0], [7, w, a, n], [0, a, 0, 0],
                   [4, a, 0, n - f], [0, w, 0, 0]]


def extended():
    for start, step, length, period in [(65535, 1, 1051, 1), (5, 96, 2048, 11), (99, 5687, 3172, 83)]:
        keys = [(start + step * i) % LIMIT for i in range(length)]
        rows = []
        for i, who in enumerate(keys):
            high = i % period + 1 if i != length // 2 else 1023
            rows.extend([[2 + (i & 1), who, 0, high], [3 - (i & 1), who, 0, 29]])
            if i % 3 == 1:
                rows.append([0, keys[i // 3], 0, 0])
        rows.extend([[4, start, 0, CAP], [7, start, keys[-1], 2], [2, keys[2], 0, CAP]] +
                    [[3, keys[2], 0, CAP]] * 5 + [[5, keys[2], 7, CAP], [6, keys[2], 7, 0]])
        yield rows + [[0, who, 0, 0] for who in reversed(keys)]
    yield [[3, 1, 0, 32], [2, 1, 0, 32], [2, 2, 0, 1024], [2, 3, 0, 9],
           [7, 1, 2, 64], [0, 1, 0, 0], [0, 2, 0, 0], [0, 3, 0, 0]]
    yield [[op, w, a, n] for op in [*range(9), MAX] for w in [0, 65535, 65536, MAX]
           for a in [0, 1, 65535, 65536, MAX] for n in [0, 1, 2, CAP, CAP + 1, MAX]]
    seed = 9653
    keys = [0, 1, 2, 63, 64, 65, 127, 128, 255, 256, 1023, 1024, 32768, 65534, 65535]
    events = [[op, i, 0, CAP] for op in (2, 3) for i in keys]
    for _ in range(8192):
        seed = (seed * 6364136223846793005 + 1442695040888963407) & MAX
        op = (seed >> 24) % 8
        w = keys[(seed >> 10) % len(keys)]
        a = keys[(seed >> 33) % len(keys)] if op in (1, 5, 6, 7) else 0
        n = 0 if op in (0, 1, 6) else (seed >> 13) % CAP + 1
        events.append([op, w, a, n])
    yield events + [[op, i, i if op else 0, 0] for i in keys for op in (0, 1)]
    keys = [int.from_bytes(((40503 * i + 65535) % LIMIT).to_bytes(2, "little"), "big")
            for i in range(4096)]
    yield ([[2, k, 0, k % 511 + 22] for k in keys] +
           [[op, k, k, n] for op, n in [(5, 20), (6, 0)] for k in reversed(keys)] +
           [[7, k, keys[i - 1], 11] for i, k in enumerate(keys)] +
           [[0, k, 0, 0] for k in keys])
    yield [[2, 65535, 0, CAP]] * LIMIT
    keys = [(i * 40503) % LIMIT for i in range(LIMIT // 4)]
    yield [[op, i, i if op in (5, 6) else 0, CAP if op in (3, 5) else 0]
           for op in (3, 5, 6, 0) for i in keys]


def declarations(f, i, events, rows):
    body = ",".join("⟨" + encode(event)[1:-1] + "⟩" for event in events)
    f.write(f"def e{i} : List Event := [{body}]\n")
    f.write(f"def r{i} : List Row := {encode(rows)}\n")
    f.write(f"theorem ok{i} : Certified e{i} r{i} := certify e{i} r{i} "
            "(by decide +kernel) (by decide +kernel)\n")
    if i == 1:
        for j in range(11):
            changed = [r.copy() for r in rows]
            changed[11][j] ^= 1
            f.write(f"theorem reject{j} : (run {{}} e{i}).2 ≠ {encode(changed)} := by decide +kernel\n")


def compare(binary, lean, log):
    stats = dict(frames=0, events=0, ok=0, failed=0, kernel_frames=0, kernel_events=0, rejected=0)
    covered = set()
    with (channel(binary, "0") as rust, channel(binary, "0", variant=6) as small,
          channel(binary, "0", variant=7) as indexed,
          channel(*lean, "-R", "proof/ledger", "--run", "proof/ledger/Check.lean") as model,
          log.open("w", encoding="utf-8") as f):
        f.write("import Frame\nopen Book\n")
        for kernel, traces in [(True, examples()), (False, extended())]:
            for events in traces:
                i = stats["frames"]
                actual = rust(events)
                expected = model(events)
                if actual[0] != 38 or expected[0] != 38 or len(actual) != 2 or len(expected) != 2:
                    raise AssertionError(encode([i, actual[0], expected[0]]))
                for variant, ask in [(6, small), (7, indexed)]:
                    if ask(events) != expected:
                        raise AssertionError(encode([i, variant]))
                rows = actual[1]
                if len(rows) != len(events) or len(expected[1]) != len(events):
                    raise AssertionError(encode([i, len(events), len(rows), len(expected[1])]))
                for j, (event, got, want) in enumerate(zip(events, rows, expected[1])):
                    if got != want or len(got) != 11 or any(type(x) is not int for x in got):
                        raise AssertionError(encode([i, j, event, got, want]))
                    covered.add((event[0], got[0]))
                    stats["ok" if got[0] else "failed"] += 1
                stats["frames"] += 1
                stats["events"] += len(rows)
                if kernel:
                    declarations(f, i, events, rows)
                    stats["kernel_frames"] += 1
                    stats["kernel_events"] += len(rows)
                    stats["rejected"] += 11 if i == 1 else 0
        if not all((op, ok) in covered for op in range(8) for ok in (0, 1)):
            raise AssertionError(encode(sorted(covered)))
        for events, fault in [([], [-1, 4, 0]), ([[0, 0, 0, 0]] * (LIMIT + 1), [-1, 4, LIMIT + 1]),
                              ([[0, 0, 0, 0], [1, 2, 3]], [-1, 27, 1]), ([[2, -1, 0, 1]], [-1, 27, 0])]:
            if any(ask(events) != fault for ask in (rust, small, indexed)):
                raise AssertionError(encode(fault))
    stats["compact"] = [6, 7]
    return stats


if __name__ == "__main__":
    binary, toolchain, out = sys.argv[1:]
    lean = ["lean", toolchain, "-DwarningAsError=true"]
    log = Path(out, "Instances.lean")
    stats = compare(binary, lean, log)
    subprocess.run([*lean, "-R", out, log], check=True)
    print(encode(stats))
