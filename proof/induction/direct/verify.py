import json
import runpy
import subprocess
import sys
from pathlib import Path


shared = runpy.run_path(str(Path(__file__).resolve().parents[1] / "compare.py"))
same, packet, record, render = (shared[k] for k in ("same", "packet", "record", "render"))
MAX = (1 << 64) - 1


def stream(mask, view, guard, sinks=(0, 1, 2, 3), slots=(0, 1, 2, 3)):
    cells = [[10, i] for i in slots] + guard
    cells += [[54, len(cells) - 1]] + [[48, j] for j in sinks]
    return [1, 4, [], mask, view, [1, 0, [], cells]]


def instances():
    for file in (0, 1, 5):
        yield json.loads(Path(f"streams/{file}.json").read_text()), None
    for op in (35, 40):
        for slot in range(4):
            if op == 40 and slot == 0:
                continue
            mask, view = [(12, 1), (4, 1), (8, 1), (255, op % 2)][slot]
            order = (3, 1, 0, 2)
            k = order.index(slot)
            yield stream(mask, view, [[op, k, k]], tuple(order.index(j) for j in range(4)), order), None
    yield stream(255, 0, [[32, 0, 1], [40, 4, 4]]), [[2, 1, 0, 2], [2, MAX, 0, 1]]
    yield stream(255, 0, [[40, 1, 0]]), [[2, 1, 0, 2]]
    yield stream(255, 0, [[35, 3, 3]], (0, 2, 1, 3)), [[2, 1, 0, 2]]
    yield stream(255, 0, [[40, 0, 0]], slots=(0, 1, 2, 4)), [[0, 1, 0, 0], [2, 1, 0, 9]]


def groups(mask):
    if mask == 255:
        yield [[2, 1, 0, 23], [3, 1, 0, 2], [5, 1, 9, 12], [6, 2, 9, 0], [1, 1, 9, 0],
               [6, 1, 9, 0], [7, 1, 2, 21], [4, 2, 0, 19], [0, 2, 0, 0], [5, 2, 9, 2]]
        yield [[0, 1, 0, 0], [8, 2, 0, 0]]
    else:
        op = 3 if mask == 8 else 2
        second = 3 if mask == 12 else op
        yield [[op, 0, 0, 1], [second, 65535, 0, 10**9], [op, 65536, 0, 1], [op, 0, 1, 1],
               [op, 0, 0, 0], [second, 0, 0, 10**9 + 1], [op, 0, 0, MAX]]
        yield [[op, 1, 0, 1], [op, 2, 0, 2], [{4: 3, 8: 2, 12: 4}[mask], 1, 0, 1]]
    yield [[MAX, 0, 0, 1]]


def witness(f, index, name, kind, mask, rows, reply):
    events = "[" + ",".join(map(record, rows)) + "]"
    xs, r = f"xs{index}", f"r{index}"
    f.write(f"def {xs} : List Book.Event := {events}\n")
    f.write(f"def {r} : Answer := {render(reply, rows)}\n")
    prefix = f"q{name} {mask} [] ({xs}.map Direct.wire) {r}"
    arguments = f"valid{name} "
    if kind == "necessary":
        claim = (f"Direct.detects q{name} 4 [] {mask} = false ∧ "
                 f"Snapshot {prefix} Book.step compact ∧ Direct.fast Book.step {{}} {mask} {xs} ≠ {r}")
        arguments += "(by decide +kernel) (by decide +kernel) (by decide +kernel)"
    else:
        arguments += f"hot{name} "
        if kind == "receipt":
            claim = f"Snapshot {prefix} Book.step compact ∧ Direct.fast compact {{}} {mask} {xs} = {r}"
        elif kind == "mixed":
            claim = (f"CachedSnapshot {prefix} ∧ "
                     f"∀ b, Direct.fast (cacheEngine b) {{}} {mask} {xs} = {r}")
        else:
            claim = f"Snapshot {prefix} audited audited ∧ Direct.fast projected 0 {mask} {xs} = {r}"
            arguments += "(by decide +kernel) "
        arguments += "(by decide +kernel) (by decide +kernel)"
    f.write(f"theorem result{index} : {claim} := Direct.{kind} {arguments}\n")


def verify(ask, dest):
    checks = executions = faults = bypasses = counterexamples = 0
    dest.write("import Evidence\nopen Adaptive\n")
    for name, (spec, negative) in enumerate(instances()):
        same(spec[:3], [1, 4, []])
        mask, view = spec[3:5]
        op, key, pack, graph = ask(39, spec)
        projection = view == 1 and mask in (4, 8, 12)
        variants = list(range(8)) if projection else [0, 1, 2, 3, 5, 6, 7]
        default = 4 if projection else 2
        same([op, graph[1], graph[3:]], [39, [4, 0, mask, view], [variants, default]])
        dest.write(f"def q{name} : Zyme.Packet := {packet(ask, spec, pack, graph)}\n")
        dest.write(f"theorem valid{name} : Zyme.check q{name} = some () := by decide +kernel\n")
        if negative is None:
            dest.write(f"theorem hot{name} : Direct.detects q{name} 4 [] {mask} = true := by decide +kernel\n")
            dest.write(f"theorem any{name} : Direct.Preserved q{name} [] {mask} := "
                       f"(Direct.direct valid{name} hot{name}).2.2.2\n")
            kind = "credit" if projection else "mixed" if view == 1 else "receipt"
            bypasses += 1
        else:
            kind = "necessary"
            counterexamples += 1
        for rows in groups(mask) if negative is None else [negative]:
            baseline = ask(41, spec, rows)
            failed = baseline[0] == -1
            faults += int(failed)
            if not failed:
                same(baseline[-1], default)
            for variant in variants:
                same(ask(40, key, pack, variant, rows), baseline if failed else [*baseline[:-1], variant])
                executions += 1
            same(ask(41, [*spec[:4], view + 2, spec[5]], rows),
                 baseline if failed else [*baseline[:5], [], default])
            witness(dest, checks, name, kind, mask, rows, baseline)
            checks += 1
    proofs = [f"``result{i}" for i in range(checks)]
    dest.write("run_cmd Direct.inspectProofs [" + ",".join(proofs) + "]\n")
    return dict(ok=True, packets=name + 1, direct=bypasses, counterexamples=counterexamples,
                kernel_cases=checks, variants_checked=executions, faults=faults)


if __name__ == "__main__":
    binary, toolchain, out = sys.argv[1:]
    file = Path(out, "DirectCases.lean")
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
