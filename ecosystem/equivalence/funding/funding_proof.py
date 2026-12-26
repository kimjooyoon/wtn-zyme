from copy import deepcopy
from itertools import product

from holdings_proof import MAX, solve
from model import digest, packed


def formula(ch, code, index):
    _, (version, reads, body, outputs, pool, graph) = ch(12, code)
    assert version == 4 and not reads and not pool and graph[:2] == [1, 0]
    nodes, roots = graph[2:]
    assert roots == list(range(len(body), len(nodes)))
    assert [tag for tag, _, _ in outputs] == [[9, 0, 0, 0], [0, 9, 9], [9] * 6][index]
    constraints = ["(set-logic QF_LIA)"]
    bounds = [
        [MAX, MAX, 10**9, 10**9],
        [4096, 4097, 1, MAX, MAX, MAX, MAX, MAX, 2, 3],
        [MAX] * 3 + [1, MAX, MAX] + [1] * 5,
    ][index]
    for k, top in enumerate(bounds):
        constraints.extend([f"(declare-const x{k} Int)", f"(assert (<= 0 x{k} {top}))"])
    failed = []
    for i, (op, a, b) in enumerate(body):
        node, kind, ty, effect, value, deps = nodes[i]
        assert node == 2 and kind == op and not effect
        if op in (1, 10):
            assert value == a and not deps and ty == 1
            expr = str(a) if op == 1 else f"x{a}"
        else:
            assert deps == [a, b] and max(deps) < i and value == 0
            if op == 36:
                expr = f"(ite (<= v{a} v{b}) v{a} v{b})"
            elif op == 43:
                expr = f"(ite (>= v{a} v{b}) (- v{a} v{b}) 0)"
            elif op == 45:
                expr = f"(ite v{a} v{b} 0)"
            else:
                symbol = {32: "+", 33: "-", 35: ">=", 38: "div", 39: "mod", 40: "=", 41: "and", 42: "or"}[
                    op
                ]
                if op in (38, 39):
                    assert body[b][0] == 1 and body[b][1] > 0
                expr = f"({symbol} v{a} v{b})"
        sort = {1: "Int", 4: "Bool"}[ty]
        constraints.append(f"(define-fun v{i} () {sort} {expr})")
        if ty == 1:
            failed.append(f"(not (<= 0 v{i} {MAX}))")
    if index == 0:
        constraints.extend(
            [
                "(define-fun use () Int (ite (> x2 x0) (- x2 x0) 0))",
                "(define-fun after () Int (- use (div (+ (* 5 use) 99) 100)))",
            ]
        )
        wanted = [
            "(and (= x3 use) (>= x1 use) (> after 0))",
            "(ite (>= x0 x2) (- x0 x2) 0)",
            "(ite (>= x1 use) (- x1 use) 0)",
            "after",
        ]
    elif index == 2:
        constraints.extend(
            [
                "(define-fun open_now () Bool (and (= x3 0) (< x0 x1)))",
                "(define-fun reserved_now () Bool (and (= x3 1) (< x0 x2)))",
            ]
        )
        wanted = [
            "open_now",
            "reserved_now",
            "(and open_now (>= x4 x5) (= x6 1) (= x7 1))",
            "(and open_now (= x8 1) (= x9 1))",
            "(and reserved_now (= x6 1) (= x8 1) (= x10 1))",
            "(or open_now reserved_now)",
        ]
    else:
        constraints.append("(define-fun deficit () Int (ite (> x4 x3) (- x4 x3) 0))")
        wanted = [
            "deficit",
            "(and (= x2 1) (<= x1 x0))",
            "(and (<= x1 x0) (<= deficit x5) (<= x6 x7) (or (= x9 0) (= x9 x8)))",
        ]
    assert len(roots) == len(wanted) == len(outputs)
    for root, (tag, source, _), goal in zip(roots, outputs, wanted):
        assert nodes[root] == [3, tag, 4 if tag == 9 else 1, 0, 0, [source]]
        failed.append(f"(distinct v{source} {goal})")
    constraints.extend(["(assert (or " + " ".join(failed) + "))", "(check-sat)", ""])
    return "\n".join(constraints)


def verify(ch, spec):
    results = []
    for i, edits in enumerate(
        [
            [(4, [1, 19]), (6, [1, 1]), (10, [40, 7, 3])],
            [(12, [35, 1, 0]), (16, [35, 15, 5]), (17, [35, 6, 7]), (21, [41, 19, 20])],
        ]
    ):
        job = spec["policy"][i]
        code = ch(19, job)[1]
        assert code == spec["code"][i]
        checks = [solve(formula(ch, code, i), b"unsat")]
        for pos, replacement in edits:
            mutation = deepcopy(job)
            mutation[3][pos] = replacement
            mutant = ch(19, mutation)[1]
            checks.append(solve(formula(ch, mutant, i), b"sat"))
        results.append(checks)
    rows = []
    for (f, e), a, delta in product(
        [(0, 0), (1, 1), (0, 20), (3, 19), (19, 21), (20, 500), (0, MAX), (MAX, MAX)],
        [0, 1, 2, 19, 20, 21, 22, 40, 41, 10**9],
        [-1, 0, 1],
    ):
        u = max(0, a - f)
        expected = min(10**9, max(0, u + delta))
        args = [f, e, a, expected]
        net = u - (5 * u + 99) // 100
        wanted = [
            [5, expected == u and e >= u and net > 0],
            [0, max(0, f - a)],
            [0, max(0, e - u)],
            [0, net],
        ]
        assert ch(34, spec["code"][0], args, [])[3] == [1, wanted]
        rows.append([args, wanted])
    for (cap, n), more, (count, target, gap), (end, until), state, which in product(
        [(1, 2), (2, 2), (4096, 4097)],
        [0, 1],
        [(0, 1, 0), (3, 5, 2), (20, 20, 0), (MAX, 1, 0)],
        [(10, 9), (10, 10), (10, MAX)],
        [1, 2],
        range(4),
    ):
        args = [cap, n, more, count, target, gap, end, until, state, which]
        delta = max(0, target - count)
        expand = n <= cap and delta <= gap and end <= until and which in (0, state)
        wanted = [[0, delta], [5, more == 1 and n <= cap], [5, expand]]
        assert ch(34, spec["code"][1], args, [])[3] == [1, wanted]
        rows.append([args, wanted])
    return [len(rows), digest(packed(rows)), *results]
