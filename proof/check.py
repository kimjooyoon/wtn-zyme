import hashlib
import json
import subprocess
import sys
from contextlib import contextmanager
from copy import deepcopy
from pathlib import Path

MAX = (1 << 64) - 1
EDGE = [0, 1, 2, 127, 128, (1 << 32) - 1, 1 << 32, 1 << 63, MAX - 1, MAX]


def encode(value):
    return json.dumps(value, separators=(",", ":"))


def equal(got, expected):
    if encode(got) != encode(expected):
        raise AssertionError(encode([got, expected]))


@contextmanager
def channel(*argv):
    with subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        def send(*cells):
            proc.stdin.write(encode(cells) + "\n")
            proc.stdin.flush()
            return json.loads(proc.stdout.readline())

        try:
            yield send
        finally:
            proc.stdin.close()
        if proc.wait():
            raise subprocess.CalledProcessError(proc.returncode, argv)


def jobs():
    yield [[10, 0], [10, 1], [32, 0, 1], [34, 2, 2], [48, 3]]
    for op in range(32, 47):
        cells = [[10, 0], [10, 1]]
        if op in (41, 42, 46):
            cells.extend([[35, 0, 1], [40, 0, 1], [op, 2, 3]])
        elif op == 45:
            cells.extend([[35, 1, 0], [45, 2, 0]])
        else:
            cells.append([op, 0, 1])
        cells.append([54 if op in (35, 40, 41, 42, 46) else 48, len(cells) - 1])
        yield cells
    yield [[1, 127], [1, 1], [32, 0, 1], [1, 128], [40, 2, 3], [54, 4], [48, 2]]
    yield [[1, MAX], [1, 256], [38, 0, 1], [48, 2], [39, 0, 1], [48, 4]]
    yield [[10, 255], [1, MAX], [44, 1, 0], [48, 2], [35, 0, 2], [54, 4]]
    yield [[10, 1], [10, 0], [43, 1, 0], [43, 1, 0], [37, 3, 2], [48, 4], [48, 2]]
    yield [[10, 0], [10, 1], [38, 0, 1], [33, 1, 0], [48, 3], [48, 2], [48, 3]]
    yield [[10, 0], [10, 0], [1, 0], [40, 0, 2], [54, 3], [45, 3, 1], [48, 5]]
    seed = 97
    for i in range(24):
        cells = [[10, 0], [10, 1], [44, 0, 1], [1, EDGE[i % len(EDGE)]], [36, 2, 3]]
        for _ in range(8 + i):
            seed = (seed * 6364136223846793005 + 1) & MAX
            a = len(cells) - 1
            b = (seed >> 17) % (a + 1)
            if seed & 4:
                a, b = b, a
            cells.append([(36, 37, 43, 44)[(seed >> 9) % 4], a, b])
        last = len(cells) - 1
        cells.extend([[35, last, 2], [54, last + 1], [48, last], [48, last // 2]])
        yield cells


def rows(n, i):
    if not n:
        return [[]]
    if n == 256:
        return [[0] * 255 + [x] for x in EDGE]
    if i < 16:
        return [[x, y] for x in EDGE for y in EDGE]
    return [[(x + j * 40369 * (i + 1)) & MAX for j in range(n)] for x in EDGE]


def packet(ask, cells, src, arity):
    op, graph = ask(4, src)
    equal([op, *graph[:2]], [4, 1, 0])
    op, (ver, reads, code, roots, pool, dag) = ask(12, src)
    v4 = arity or any(t == 9 for t, _, _ in roots) or any(o > 35 for o, _, _ in code)
    equal([op, ver, reads, pool, dag], [12, 4 if v4 else 1, [], [], graph])
    return [cells, src, arity, code, roots, *graph[2:]]


def mutations(base):
    for field, path, value in [
        (0, (2, 0), 33), (0, (2, 2), 2), (0, (3, 0), 41),
        (3, (2, 1), 1), (4, (0, 1), 2), (5, (0, 2), 4),
        (5, (2, 3), 1), (5, (2, 5), [1, 0]),
    ]:
        q = deepcopy(base)
        q[field][path[0]][path[1]] = value
        yield q
    for field, value in [
        (1, base[1][:-1]), (1, base[1] + [128]), (1, base[1] + [11, 0]),
        (1, base[1] + [256]), (1, [10, 0, 10, 1, 33, 4, 34, 48]),
        (2, 3), (6, [2]),
    ]:
        q = deepcopy(base)
        q[field] = value
        yield q
    q = deepcopy(base)
    q[3][2][0] = q[5][2][1] = 33
    yield q


def execute(ask, epoch, src, arity, inputs, expected):
    epoch += 1
    equal(ask(0, src), [0, epoch, []] + ([arity] if arity else []))
    equal(len(expected), len(inputs))
    for row, (status, data) in zip(inputs, expected):
        if status == 7:
            equal(ask(9, epoch, [row]), [-1, 7, 0])
            equal(ask(1, epoch, [], row), [-1, 7, data])
        else:
            equal(status, 0)
            equal(ask(9, epoch, [row]), [9, epoch, [[int(x) for _, x in data]]])
            equal(ask(1, epoch, [], row), [1, epoch + 1, data])
            epoch += 1
    return epoch


def run(ask, certify):
    epoch = count = rejects = trials = faults = 0
    for i, cells in enumerate(jobs()):
        cmd, src, arity, reads, effects, lock = ask(19, [1, 0, [], cells])
        equal([cmd, reads, effects, lock], [19, [], 0, []])
        inputs = rows(arity, i)
        for variant in range(2):
            q = packet(ask, cells, src, arity)
            ref, expected = certify(*q, inputs)
            if not i and not variant:
                for fake in mutations(q):
                    equal(certify(*fake, []), None)
                    rejects += 1
            epoch = execute(ask, epoch, src, arity, inputs, expected)
            trials += len(inputs)
            faults += sum(status == 7 for status, _ in expected)
            src = ref
        count += 1
    return dict(jobs=count, certificates=count * 2, rejected=rejects, rows=trials, faults=faults)


def expand(spec, definitions):
    _, mask, deps, body = spec
    equal(mask, 0)
    nodes = []

    def inline(imports, cells, ids):
        for row in cells:
            op = row[0]
            if op == 12:
                _, _, _, fx, refs, tree, _ = definitions[imports[row[1]]]
                equal(fx, 0)
                ids.append(inline(refs, tree, [ids[i] for i in row[2:]]))
            else:
                if len(nodes) >= 2048 or op not in (1, 10, 48, 54, *range(32, 47)):
                    raise ValueError(26)
                args = row[1:] if op in (1, 10) else [ids[i] for i in row[1:]]
                ids.append(len(nodes))
                nodes.append([op, *args])
        return ids[-1]

    inline(deps, body, [])
    return nodes


def bundle_proof(ask, certify, bundle):
    op, key, (version, spec, definitions, src) = bundle
    equal([op, version], [20, 1])
    equal(ask(21, key, bundle[2]), [21, src, [k for k, _ in definitions]])
    cells = expand(spec, dict(definitions))
    n = 1 + max((cell[1] for cell in cells if cell[0] == 10), default=-1)
    q = packet(ask, cells, src, n)
    if certify(*q, []) is None:
        raise ValueError(23)
    return [36, key, hashlib.sha256(encode(q).encode()).hexdigest(), q]


def verify_catalog(ask, certify):
    _, catalog, _ = ask(28)
    keys = [bundle_proof(ask, certify, ask(29, i))[1:3]
            for i, _, _, _, fx, _ in catalog if fx == 0]
    equal(len(keys), 8)
    script = json.loads(Path("ci/2.json").read_bytes())
    _, _, trace = ask(31, script)
    keys.append(bundle_proof(ask, certify, trace[3][4])[1:3])
    return keys


def main():
    binary, toolchain, directory, mode = sys.argv[1:]
    log = Path(directory, "Instances.lean")
    lean = ["lean", toolchain, "-DwarningAsError=true"]
    with channel(binary, "0") as ask, channel(*lean, "-R", "proof", "--run", "proof/Check.lean", log) as certify:
        if mode == "0":
            summary = run(ask, certify)
            summary["bundles"] = verify_catalog(ask, certify)
            replies = [summary]
        elif mode == "1":
            raw = sys.stdin.buffer.read(1048577)
            if len(raw) > 1048576:
                raise ValueError(4)
            replies = [bundle_proof(ask, certify, json.loads(raw))]
        else:
            raise ValueError(12)
    subprocess.run([*lean, "-R", directory, log], check=True)
    for reply in replies:
        print(encode(reply))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, AssertionError, IndexError, TypeError, RecursionError, subprocess.CalledProcessError):
        if sys.argv[-1] != "1":
            raise
        print("[-1,23,0]")
        sys.exit(1)
