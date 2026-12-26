import json
import subprocess
import sys
from pathlib import Path


def array(value):
    if type(value) is int and 0 <= value < 1 << 64:
        return str(value)
    if type(value) is list:
        return "[" + ",".join(map(array, value)) + "]"
    raise ValueError(value)


def record(xs):
    return "⟨" + ",".join(map(array, xs)) + "⟩"


def same(a, b):
    if json.dumps(a) != json.dumps(b):
        raise AssertionError([a, b])


def feedback(mask, view):
    cells = [[10, i] for i in [0, 1, 2, 3, 4, 5, 6, 9]]
    cells += [[1, 1], [1, 2], [1, 17], [35, 0, 8], [32, 6, 8], [39, 7, 10],
              [40, 5, 8], [45, 14, 13], [40, 5, 9], [45, 16, 6],
              [32, 4, 15], [32, 18, 17], [54, 11], [48, 12], [48, 1], [48, 2], [48, 3], [48, 19]]
    return [1, 6, [0], mask, view, [1, 0, [], cells]]


def cases():
    deposit = [1, 2, 1, 0, 10, 0]
    skip = [0, 4, 1, 0, 0, 1]
    yield feedback(255, 0), [
        [deposit, [1, 0, 1, 0, 0, 0], skip, [1, 4, 1, 0, 1, 1], [1, 7, 1, 2, 2, 1],
         [1, 5, 1, 8, 0, 1], [1, 6, 2, 8, 0, 0], [1, 6, 1, 8, 0, 0],
         [1, 4, 1, 0, 0, 2], [1, 1, 1, 8, 0, 0]],
        [skip, skip],
        [deposit, [1, 8, 1, 0, 0, 0]],
        [deposit, [0, 2, 1, 0, (1 << 64) - 1, 2]],
    ]
    yield feedback(12, 1), [
        [deposit, [1, 3, 9, 0, 1, 1], [1, 2, 65536, 0, 30, 0], skip,
         [1, 3, 1, 0, 1, 1], [1, 2, 2, 0, 3, 2]],
        [deposit, [1, 4, 1, 0, 2, 0]],
    ]
    direct = json.loads(Path("streams/0.json").read_text())
    yield direct, [[[2, 0, 0, 10], [3, 1, 0, 7], [2, 0, 0, 0], [3, 65535, 0, 10**9]]]
    yield feedback(255, 1), [
        [deposit, [1, 4, 1, 0, 11, 0], skip, [1, 2, 1, 0, 1, 1]],
        [deposit, [1, 3, 1, 0, 1, 1], [1, 5, 1, 8, 14, 0], [1, 6, 2, 8, 0, 0],
         [1, 1, 1, 8, 0, 0], [1, 6, 1, 8, 0, 0], [1, 7, 1, 2, 21, 0],
         [1, 4, 2, 0, 0, 2], [1, 0, 1, 0, 0, 0], [1, 5, 2, 8, 2, 0],
         [1, 2, 1, 0, 1, 1], [1, 6, 1, 8, 0, 0]],
        [deposit, skip, [1, 5, 1, 8, 6, 0], [1, 8, 1, 0, 0, 0]],
        [deposit, [1, 5, 1, 8, 6, 0], [0, 2, 1, 0, (1 << 64) - 1, 1]],
    ]
    mixed = json.loads(Path("streams/5.json").read_text())
    yield mixed, [
        [[2, 65535, 0, 10**9]] * 4 + [[2, 65535, 0, 294967295], [3, 65535, 0, 1],
         [7, 65535, 0, 21], [4, 0, 0, 19], [5, 65535, 65535, 10**9],
         [6, 65535, 65535, 0], [5, 65535, 65535, 3], [1, 0, 65535, 0]],
        [[3, 1, 0, 40], [5, 1, 2, 20], [5, 1, 0, 20], [6, 1, 2, 0], [6, 1, 0, 0],
         [5, 1, 1, 20], [6, 1, 1, 0], [1, 1, 2, 0], [7, 1, 2, 40], [4, 2, 0, 1],
         [2, 0, 0, (1 << 64) - 1], [4, 65536, 0, 1], [7, 2, 65536, 2]],
    ]


def packet(ask, spec, pack, graph):
    job = spec[5]
    o, src, arity, reads, effects, lock = ask(19, job)
    same([o, src, reads, effects, lock], [19, pack[6][3], [], 0, []])
    op, (_, rs, code, roots, pool, dag) = ask(12, src)
    same([op, rs, pool, dag], [12, [], [], graph[2]])
    same(ask(4, src), [4, dag])
    same(dag[:2], [1, 0])
    labels = "[" + ",".join("(" + array(row)[1:-1] + ")" for row in dag[2]) + "]"
    return "⟨" + ",".join([array(job[3]), array(src), array(arity), array(code), array(roots),
                         labels, array(dag[3])]) + "⟩"


def render(reply, rows):
    if reply[0] == -1:
        same(reply[1:], [reply[1], len(rows) - 1])
        return f".inl ({array(reply[1])},{array(reply[2])})"
    op, state, last, consumed, emitted, log, _ = reply
    same([op, consumed, emitted], [41, len(rows), len(log)])
    items = ",".join("⟨" + array(i) + "," + record(e) + "," + array(r) + "⟩" for i, e, r in log)
    return ".inr (" + record([state, last, consumed]) + ",[" + items + "])"


def verify(ask, dest):
    checks = executions = faults = 0
    dest.write("import Audit\nopen Adaptive\n")
    for i, (spec, groups) in enumerate(cases()):
        op, key, pack, graph = ask(39, spec)
        same([op, graph[1]], [39, [spec[1], len(spec[2]), spec[3], spec[4]]])
        variants = [0, 1, 2, 3, 5, 6, 7]
        project = spec[4] == 1 and spec[3] in (4, 8, 12)
        if project:
            variants.insert(4, 4)
        same(graph[3], variants)
        data = packet(ask, spec, pack, graph)
        dest.write(f"def q{i} : Zyme.Packet := {data}\n")
        dest.write(f"theorem valid{i} : Zyme.check q{i} = some () := by decide +kernel\n")
        for rows in groups:
            baseline = ask(41, spec, rows)
            faults += int(baseline[0] == -1)
            for variant in variants:
                got = ask(40, key, pack, variant, rows)
                same(got, baseline if baseline[0] == -1 else [*baseline[:-1], variant])
                executions += 1
            hidden = baseline if baseline[0] == -1 else [*baseline[:5], [], baseline[6]]
            same(ask(41, [*spec[:4], spec[4] + 2, spec[5]], rows), hidden)
            result = render(baseline, rows)
            dest.write(f"def expected{checks} : Answer := {result}\n")
            args = f"q{i} {array(spec[3])} {array(spec[2])} {array(rows)} expected{checks}"
            if spec[4] == 0:
                claim, proof = f"Snapshot {args} Book.step compact", f"receipt_case {args} valid{i}"
            elif project:
                claim, proof = f"Snapshot {args} audited audited", f"audit_case {args} valid{i} (by decide)"
            else:
                claim, proof = f"CachedSnapshot {args}", f"mixed_case {args} valid{i}"
            dest.write(f"theorem witness{checks} : {claim} := {proof} (by decide +kernel)\n")
            checks += 1
    return dict(ok=True, packets=i + 1, kernel_cases=checks, variants_checked=executions, faults=faults)


if __name__ == "__main__":
    binary, toolchain, out = sys.argv[1:]
    file = Path(out, "Flows.lean")
    with subprocess.Popen([binary, "0"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
        def request(*args):
            p.stdin.write(json.dumps(args, separators=(",", ":")) + "\n")
            p.stdin.flush()
            return json.loads(p.stdout.readline())

        with file.open("w", encoding="utf-8") as sink:
            stats = verify(request, sink)
        p.stdin.close()
        if p.wait():
            raise subprocess.CalledProcessError(p.returncode, binary)
    subprocess.run(["lean", toolchain, "-DwarningAsError=true", "-R", out, file], check=True)
    print(json.dumps(stats, separators=(",", ":")))
