from copy import deepcopy
from itertools import product

from holdings_proof import MAX, solve
from model import digest, packed


def query(channel, code):
    _, (version, reads, body, outputs, pool, graph) = channel(12, code)
    assert version == 4 and not reads and not pool and graph[:2] == [1, 0]
    nodes, roots = graph[2:]
    assert len(nodes) == len(body) + 3 and roots == list(range(len(body), len(nodes)))
    assert [tag for tag, _, _ in outputs] == [9, 0, 0]
    terms = ["(set-logic QF_LIA)"]
    for i in range(4):
        terms.extend([f"(declare-const x{i} Int)", f"(assert (<= 0 x{i} {MAX}))"])
    fails = []
    for i, (op, a, b) in enumerate(body):
        kind, inst, t, effect, value, refs = nodes[i]
        assert kind == 2 and inst == op and not effect
        if op in (1, 10):
            assert value == a and refs == [] and (op != 10 or a < 4)
            expr = str(a) if op == 1 else f"x{a}"
        else:
            assert refs == [a, b] and max(refs) < i and not value
            if op == 43:
                expr = f"(ite (< v{a} v{b}) 0 (- v{a} v{b}))"
            else:
                fn = {35: ">=", 40: "=", 41: "and", 42: "or"}[op]
                expr = f"({fn} v{a} v{b})"
        ty = {1: "Int", 4: "Bool"}[t]
        terms.append(f"(define-fun v{i} () {ty} {expr})")
        if t == 1:
            fails.append(f"(not (<= 0 v{i} {MAX}))")
    wants = [
        "(and (> x0 0) (<= x2 x1) (= x3 1))",
        "(ite (= x0 0) 0 (- x0 1))",
        "(ite (<= x1 x2) 0 (- x1 x2))",
    ]
    for r, (tag, source, _), expect in zip(roots, outputs, wants):
        assert nodes[r] == [3, tag, 4 if tag == 9 else 1, 0, 0, [source]]
        fails.append(f"(distinct v{source} {expect})")
    terms.extend(["(assert (or " + " ".join(fails) + "))", "(check-sat)", ""])
    return "\n".join(terms)


def verify(channel, spec):
    code = channel(19, spec["policy"])[1]
    assert code == spec["code"]
    checks = [solve(query(channel, code), b"unsat")]
    for i, new in [(6, [35, 2, 1]), (9, [42, 8, 7]), (10, [43, 1, 4]), (11, [43, 2, 1])]:
        mutant = deepcopy(spec["policy"])
        mutant[3][i] = new
        other = channel(19, mutant)[1]
        assert code != other
        checks.append(solve(query(channel, other), b"sat"))
    rows = []
    for n, cost, spend, mask in product(
        [0, 1, 4096, MAX], [0, 1, 100, MAX], [0, 1, 100, MAX], [0, 1, 2, MAX]
    ):
        params = [n, spend, cost, mask]
        result = [[5, n > 0 and cost <= spend and mask == 1], [0, max(0, n - 1)], [0, max(0, spend - cost)]]
        assert channel(34, code, params, [])[3] == [1, result]
        rows.append([params, result])
    return [len(rows), digest(packed(rows)), *checks]
