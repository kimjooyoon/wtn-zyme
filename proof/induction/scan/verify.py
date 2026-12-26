import json
import runpy
import subprocess
import sys
from pathlib import Path


shared = runpy.run_path(str(Path(__file__).resolve().parents[1] / "compare.py"))
same, packet, array, record = (shared[k] for k in ("same", "packet", "array", "record"))
LIMIT = 65536
MAX = (1 << 64) - 1


def inputs(mask):
    deposit = [2, 1, 0, 10]
    grant = [3, 1, 0, 7]
    bad = [2, 65536, 0, MAX]
    err = (88, 72)
    yield [], None
    yield [deposit, bad, grant], None
    yield [deposit, bad, err, grant], None
    yield [err, deposit], None
    yield [deposit, [3, 1, 0], grant], None
    yield [deposit, grant, [2, 0, 0, 1, 0]], None
    yield [[MAX, 2, 0, 1], err], None
    yield [deposit, err], 0
    yield [deposit, bad, grant], 1
    yield [deposit, grant, [8, 1, 0, 0], []], 2
    if mask == 12:
        yield [deposit, [4, 1, 0, 1], grant], None
    else:
        yield [deposit, grant, [5, 1, 7, 12], [6, 2, 7, 0], [6, 1, 7, 0], [1, 1, 7, 0],
               [7, 1, 2, 15], [4, 2, 0, 1], [0, 1, 0, 0]], None


def sent(x):
    return {"Err": list(x)} if isinstance(x, tuple) else {"Ok": x}


def fault(code, at):
    return f".inl ({array(code)},{array(at)})"


def input_term(x):
    return fault(*x) if isinstance(x, tuple) else ".inr " + array(x)


def trace(data):
    pulls, calls, status = data
    entries = ",".join("⟨" + array(i) + "," + record(e) + "," + array(r) + "⟩" for i, e, r in calls)
    if status[0] == 0:
        verdict = fault(*status[1:])
    else:
        same(status[0], 1)
        verdict = ".inr " + record(status[1:])
    return "⟨" + array(pulls) + ",[" + entries + "]," + verdict + "⟩"


def witness(dest, n, key, spec, rows, stop, data):
    mask, view = spec[3:5]
    terms = ",".join(map(input_term, rows))
    sink = "(fun _ => none)" if stop is None else f"Scan.rejectAt {stop} (91,53)"
    dest.write(f"def rows{n} : List Scan.Input := [{terms}]\n")
    dest.write(f"def sink{n} : Scan.Sink := {sink}\n")
    dest.write(f"def observed{n} : Scan.Trace := {trace(data)}\n")
    args = f"{mask} {view} sink{n} rows{n} observed{n}"
    eq = f"{mask} {view} sink{n} {{}} rows{n} = observed{n}"
    proof = f"valid{key} hot{key} "
    if view % 2 == 0:
        claim = f"Scan.Agreement q{key} Book.step {{}} {args} ∧ Scan.scan compact 11 {eq}"
        theorem = "receipt"
    else:
        mixed = f"∀ b, Scan.scan (cacheEngine b) 8 {eq}"
        claim = f"Scan.Agreement q{key} audited {{}} {args} ∧ ({mixed})"
        theorem = "mixed"
        if mask == 12:
            claim += f" ∧ Scan.scan Direct.creditCell 8 {mask} {view} sink{n} 0 rows{n} = observed{n}"
            theorem = "credits"
            proof += "(by decide +kernel) "
    dest.write(f"theorem result{n} : {claim} := Scan.{theorem} {proof}"
               "(by decide +kernel) (by decide +kernel)\n")


def execute(request, spec, variants, rows, stop, repeat=0):
    sink = None if stop is None else [stop, [91, 53]]
    results = request(1, spec, [2, 0, 0, 1], repeat, list(map(sent, rows)), sink)
    same([v for v, _ in results], variants)
    baseline = results[0][1]
    for _, data in results[1:]:
        same(data, baseline)
    return baseline


def boundary(request, dest, key, spec, variants):
    mask, view = spec[3:5]
    last = ([1, 0, LIMIT, 0, 0, 0, 0, 0, 0, 0, 0] if view == 2
            else [1, LIMIT, LIMIT, 0, 0, 0, 0, 1])
    full = execute(request, spec, variants, [], 0, LIMIT)
    same(full, [LIMIT, [], [1, [], last, LIMIT, LIMIT]])
    cap = execute(request, spec, variants, [(88, 72)], 0, LIMIT)
    same(cap, [LIMIT + 1, [], [0, 4, LIMIT]])
    base = "Book.step" if view == 2 else "audited"
    mode = "false" if view == 2 else "true"
    dest.write(f"theorem full{key} : Scan.Agreement q{key} {base} {{}} {mask} {view} "
               "(Scan.rejectAt 0 (91,53)) (List.replicate Book.limit (.inr [2,0,0,1])) "
               f"{trace(full)} := Scan.full valid{key} hot{key} (by decide +kernel) "
               f"(by decide +kernel) {mode} _\n")
    dest.write(f"theorem cap{key} : Scan.Agreement q{key} {base} {{}} {mask} {view} "
               "(Scan.rejectAt 0 (91,53)) (Scan.padded ⟨2,0,0,1⟩ Book.limit (.inl (88,72))) "
               f"{trace(cap)} := Scan.capped valid{key} hot{key} (by decide +kernel) "
               "(by decide +kernel) (by decide +kernel) (by decide +kernel) _ _ _\n")


def verify(request, dest):
    def ask(*args):
        return request(0, args)

    cases = executions = faults = prefix = boundaries = 0
    names = []
    dest.write("import Boundary\nopen Adaptive\n")
    for key, (file, hidden) in enumerate((f, h) for f in (1, 5, 0) for h in (False, True)):
        spec = json.loads(Path(f"streams/{file}.json").read_text())
        spec[4] += 2 * int(hidden)
        mask, view = spec[3:5]
        same(spec[:3], [1, 4, []])
        variants = list(range(8)) if mask == 12 else [0, 1, 2, 3, 5, 6, 7]
        op, _, pack, graph = ask(39, spec)
        same([op, graph[1], graph[3]], [39, [4, 0, mask, view], variants])
        dest.write(f"def q{key} : Zyme.Packet := {packet(ask, spec, pack, graph)}\n")
        dest.write(f"theorem valid{key} : Zyme.check q{key} = some () := by decide +kernel\n")
        dest.write(f"theorem hot{key} : Direct.detects q{key} 4 [] {mask} = true := by decide +kernel\n")
        for rows, stop in inputs(mask):
            data = execute(request, spec, variants, rows, stop)
            witness(dest, cases, key, spec, rows, stop, data)
            names.append(f"result{cases}")
            cases += 1
            executions += len(variants)
            if data[2][0] == 0:
                faults += 1
                prefix += int(bool(data[1]))
        if hidden:
            boundary(request, dest, key, spec, variants)
            names.extend([f"full{key}", f"cap{key}"])
            boundaries += 2
            executions += 2 * len(variants)
    dest.write("run_cmd Direct.inspectProofs [" + ",".join("``" + n for n in names) + "]\n")
    return dict(ok=True, packets=key+1, kernel_cases=len(names), variants_checked=executions,
                short_cases=cases, short_faults=faults, faults_after_callback=prefix,
                boundary_cases=boundaries)


if __name__ == "__main__":
    toolchain, out = sys.argv[1:]
    file = Path(out, "ScanCases.lean")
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
