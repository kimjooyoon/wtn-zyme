import json
import runpy
import subprocess
import sys
from pathlib import Path


scan = runpy.run_path(str(Path(__file__).resolve().parents[1] / "scan" / "verify.py"))
same, packet, array, term, trace = (scan[k] for k in
                                    ("same", "packet", "array", "input_term", "trace"))
feedback = scan["shared"]["feedback"]
MAX = (1 << 64) - 1


def sent(x):
    return [1, list(x)] if isinstance(x, tuple) else [0, x]


def wide(view):
    port = 138 if view == 0 else 135
    cells = [[10, i] for i in (0, 1, 2, 3, 4, 64, 127, port)]
    cells += [[1, 1], [35, 0, 8], [32, 5, 8], [32, 4, 6], [54, 9], [48, 10]]
    cells += [[48, 7]] * 63 + [[48, 1], [48, 2], [48, 3], [48, 11]]
    return [1, 64, [0] * 64, 255, view, [1, 0, [], cells]]


def instances():
    deposit = [1, 2, 1, 0, 10, 0]
    skip = [0, 4, 1, 0, 2, 1]
    reject = [1, 2, 65536, 0, 4, 0]
    tail = [1, 2, 1, 0, 1, 1]
    mixed = [deposit, [1, 3, 1, 0, 7, 0], [1, 5, 1, 8, 12, 0], [1, 6, 2, 8, 0, 0],
             skip, [1, 6, 1, 8, 0, 0], [1, 7, 1, 2, 13, 0], [1, 4, 2, 0, 0, 2], tail]
    for mask, view in ((255, 0), (255, 1), (12, 1)):
        cases = [
            (mixed if mask == 255 else [deposit, skip, reject, tail, [1, 3, 2, 0, 1, 2]], 500),
            ([deposit, skip, reject, tail], 14),
            ([deposit, skip, (88, 72), tail], 500),
            ([deposit, [0, 2, 1, 0, MAX, 2], (88, 72)], 500),
            ([skip, deposit, [1, 8, 1, 0, 1, 0], []], 500),
            ([skip, skip], 0),
            ([deposit, skip, []], 500),
        ]
        for hidden in (0, 2):
            yield feedback(mask, view + hidden), cases
    fixed = json.loads(Path("streams/2.json").read_text())
    yield fixed, [([[1, 10], [2, 2], [1, 0], [3, 1]], 0), ([], 0)]
    for mask, op in ((4, 2), (8, 3)):
        seeded = feedback(mask, 1)
        seeded[2] = [11]
        bad = [1, op, 65536, 0, 1, 0]
        spend = [1, op, 1, 0, 1, 2]
        denied = [1, 5 - op, 1, 0, 1, 0]
        yield seeded, [([bad, skip, spend, bad, spend], 500), ([spend, denied], 500)]
    for view in (0, 1):
        rows = [[int(op != 0), op, 1, 0, n] + [0] * 59
                for op, n in ((2, 25), (4, 7), (0, 0), (4, 30), (2, 2), (2, 2), (2, 2))]
        yield wide(view), [(rows, 500)]


def witness(dest, index, key, spec, rows, ceiling, expected):
    mask, view = spec[3:5]
    body = ",".join(map(term, rows))
    dest.write(f"def rows{index} : List Scan.Input := [{body}]\n")
    dest.write(f"def r{index} : Feedback.Report Nat := ⟨{array(expected[0])},{trace(expected[1])}⟩\n")
    suffix = f"seed{key} 0 rows{index}"
    config = f"q{key} p{key}"
    observer = f"(Feedback.meter {ceiling})"
    parameters = f"{observer} {{}} {suffix} r{index}"
    equality = f"{observer} {{}} {suffix} = r{index}"
    arguments = f"valid{key} config{key} (by decide +kernel)"
    if view % 2 == 0:
        proof = "receipts"
        claim = (f"Feedback.Matches {config} Book.step {parameters} ∧ "
                 f"Feedback.execute {config} compact {equality}")
    else:
        proof = "mixed"
        claim = (f"Feedback.Matches {config} audited {parameters} ∧ "
                 f"(∀ b, Feedback.execute {config} (cacheEngine b) {equality})")
        if mask in (4, 8, 12):
            proof = "credits"
            arguments += " (by decide +kernel)"
            claim += f" ∧ Feedback.execute {config} Direct.creditCell {observer} 0 {suffix} = r{index}"
    dest.write(f"theorem result{index} : {claim} := Feedback.{proof} {arguments} (by decide +kernel)\n")


def verify(request, dest):
    def ask(*args):
        return request(0, args)

    checked = executions = faults = rejected = max_arity = 0
    dest.write("import Engines\nopen Adaptive\n")
    for key, (spec, cases) in enumerate(instances()):
        width, seed, mask, view = spec[1:5]
        projection = view % 2 == 1 and mask in (4, 8, 12)
        ids = list(range(8)) if projection else [0, 1, 2, 3, 5, 6, 7]
        op, _, pack, graph = ask(39, spec)
        same([op, graph[1], graph[3]], [39, [width, len(seed), mask, view], ids])
        data = packet(ask, spec, pack, graph)
        arity = ask(19, spec[5])[2]
        max_arity = max(max_arity, arity)
        if width == 64:
            same(arity, 139 if view == 0 else 136)
        dest.write(f"def q{key} : Zyme.Packet := {data}\n")
        dest.write(f"def seed{key} : Book.Row := {array(seed)}\n")
        dest.write(f"def p{key} : Feedback.Config := ⟨{width},{mask},{view}⟩\n")
        dest.write(f"theorem valid{key} : Zyme.check q{key} = some () := by decide +kernel\n")
        dest.write(f"theorem config{key} : p{key}.valid q{key} seed{key} := by decide +kernel\n")
        dest.write(f"theorem indirect{key} : Direct.detects q{key} {width} seed{key} {mask} = false "
                   ":= by decide +kernel\n")
        for rows, ceiling in cases:
            variants = request(1, spec, list(map(sent, rows)), ceiling)
            same([i for i, _ in variants], ids)
            result = variants[0][1]
            for _, other in variants[1:]:
                same(other, result)
            if view >= 2:
                same([result[0], result[1][1]], [0, []])
            verdict = result[1][2]
            if verdict[0] == 0:
                faults += 1
                if verdict[1] == 92:
                    rejected += 1
                    same(verdict, [0, 92, 14])
            witness(dest, checked, key, spec, rows, ceiling, result)
            checked += 1
            executions += len(variants)
    names = [f"``result{i}" for i in range(checked)] + [f"``indirect{i}" for i in range(key+1)]
    dest.write("run_cmd Direct.inspectProofs [" + ",".join(names) + "]\n")
    return dict(ok=True, packets=key+1, kernel_cases=checked, variants_checked=executions,
                faults=faults, rejected_callbacks=rejected, max_arity=max_arity)


if __name__ == "__main__":
    toolchain, out = sys.argv[1:]
    file = Path(out, "FeedbackCases.lean")
    with subprocess.Popen([Path(out, "runner")], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True) as proc:
        def request(*args):
            proc.stdin.write(json.dumps(args, separators=(",", ":")) + "\n")
            proc.stdin.flush()
            return json.loads(proc.stdout.readline())

        with file.open("w", encoding="utf-8") as sink:
            stats = verify(request, sink)
        proc.stdin.close()
        if proc.wait():
            raise subprocess.CalledProcessError(proc.returncode, proc.args)
    subprocess.run(["lean", toolchain, "-DwarningAsError=true", "-R", out, file], check=True)
    print(json.dumps(stats, separators=(",", ":")))
