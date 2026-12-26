import copy
import subprocess

from model import digest

MAX = 2**64 - 1


def arithmetic(channel, code):
    _, (_, reads, body, outputs, pool, graph) = channel(12, code)
    assert not reads and not pool and graph[:2] == [1, 0]
    nodes, roots = graph[2:]
    assert len(nodes) == len(body) + 2 and roots == [len(body), len(body) + 1]
    assert [r[0] for r in outputs] == [0, 9]
    query = ["(set-logic QF_LIA)"]
    for j in range(8):
        query += [f"(declare-const p{j} Int)", f"(assert (and (<= 0 p{j}) (<= p{j} {MAX})))"]
    failures = []
    for i, (op, x, y) in enumerate(body):
        tag, inst, ty, effects, value, deps = nodes[i]
        assert tag == 2 and inst == op and effects == 0
        if op in (1, 10):
            assert value == x and deps == [] and (op != 10 or x < 8)
            rhs = str(x) if op == 1 else f"p{x}"
        else:
            assert deps == [x, y] and max(deps) < i
            symbol = {32: "+", 35: ">=", 40: "=", 41: "and"}[op]
            rhs = f"({symbol} v{x} v{y})"
        if op == 32:
            failures.append(f"(> v{i} {MAX})")
        sort = {1: "Int", 4: "Bool"}[ty]
        query.append(f"(define-fun v{i} () {sort} {rhs})")
    for root, (tag, x, _), ty in zip(roots, outputs, [1, 4]):
        assert nodes[root] == [3, tag, ty, 0, 0, [x]]
    total, more = (f"v{r[1]}" for r in outputs)
    query += [
        "(define-fun gross () Int (+ p4 p5 p6 p7))",
        "(define-fun advance () Bool (and (<= p0 p1) (= p2 1) (<= gross p3)))",
        "(define-fun fail () Bool (or " + " ".join(failures) + "))",
        f"(assert (or (xor fail (> gross {MAX})) (and (not fail) (or (distinct {total} gross) (xor {more} advance)))))",
        "(check-sat)",
    ]
    return "\n".join(query) + "\n"


def solve(source, answer):
    p = subprocess.run(["z3", "-in", "-T:10"], input=source.encode(), capture_output=True, timeout=15)
    assert p.returncode == 0 and p.stdout.strip() == answer and not p.stderr, (p.stdout, p.stderr)
    return digest(source.encode())


def verify(channel, code, spec):
    alternate = channel(19, spec["alternate"])[1]
    _, arity, query = channel(27, code, alternate)
    assert arity == 8
    index, replacement, case = spec["mutant"]
    program = copy.deepcopy(spec["job"])
    program[3][index] = replacement
    mutant = channel(19, program)[1]
    assert channel(34, code, case, [])[3] == [1, [[0, 10], [5, True]]]
    assert channel(34, mutant, case, [])[3] == [1, [[0, 10], [5, False]]]
    for args in [[2, 4, 1, MAX, MAX, 1, 0, 0], [2, 4, 1, MAX, 0, MAX, 1, 0], [2, 4, 1, MAX, 0, 0, MAX, 1]]:
        assert channel(34, code, args, [])[3][:2] == [-1, 7]
    assert channel(34, code, [2, 4, 1, MAX, 0, 0, 0, MAX], [])[3] == [1, [[0, MAX], [5, True]]]
    return [
        solve(arithmetic(channel, code), b"unsat"),
        solve(query, b"unsat"),
        solve(arithmetic(channel, mutant), b"sat"),
    ]
