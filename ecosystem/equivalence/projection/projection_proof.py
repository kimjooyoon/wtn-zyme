from copy import deepcopy
from itertools import product

from holdings_proof import MAX, solve
from model import digest, packed


def query(channel, code):
    _, (version, reads, body, outputs, pool, graph) = channel(12, code)
    assert version == 4 and not reads and not pool and graph[:2] == [1, 0]
    nodes, roots = graph[2:]
    assert roots == list(range(len(body), len(nodes))) and len(nodes) == len(body) + 8
    assert [tag for tag, _, _ in outputs] == [9] + [0] * 7
    terms = ["(set-logic QF_LIA)"]
    for i, cap in enumerate([MAX, MAX, 1000000000, 3]):
        terms.extend([f"(declare-const x{i} Int)", f"(assert (<= 0 x{i} {cap}))"])
    bad = []
    for i, (op, a, b) in enumerate(body):
        tag, kind, ty, effect, value, deps = nodes[i]
        assert tag == 2 and kind == op and not effect
        if op in (1, 10):
            assert value == a and not deps and (op != 10 or a < 4)
            expr = str(a) if op == 1 else f"x{a}"
        else:
            assert deps == [a, b] and max(deps) < i and value == 0
            if op == 45:
                expr = f"(ite v{a} v{b} 0)"
            elif op == 43:
                expr = f"(ite (< v{a} v{b}) 0 (- v{a} v{b}))"
            elif op == 36:
                expr = f"(ite (< v{a} v{b}) v{a} v{b})"
            else:
                fn = {32: "+", 33: "-", 34: "*", 35: ">=", 38: "div", 39: "mod", 40: "="}[op]
                if op in (34, 38, 39):
                    assert body[b][0] == 1 and body[b][1] > 0
                expr = f"({fn} v{a} v{b})"
        sort = {1: "Int", 4: "Bool"}[ty]
        terms.append(f"(define-fun v{i} () {sort} {expr})")
        if ty == 1:
            bad.append(f"(not (<= 0 v{i} {MAX}))")
    terms.extend(
        [
            "(define-fun gross () Int (ite (= x3 3) (* 4 x2) x2))",
            "(define-fun liquid () Int (ite (= x3 2) 0 x0))",
            "(define-fun allowed () Bool (<= gross (+ liquid x1)))",
            "(define-fun f () Int (ite (>= liquid gross) gross liquid))",
            "(define-fun e () Int (- gross f))",
            "(define-fun fee () Int (ite (= x3 1) (div (+ 99 (* 5 gross)) 100) 0))",
            "(define-fun net () Int (- gross fee))",
            "(define-fun ne () Int (ite (< e net) e net))",
        ]
    )
    values = ["allowed", "(- x0 f)", "(ite allowed (- x1 e) 0)", "f", "e", "(- net ne)", "ne", "fee"]
    for root, (tag, source, _), value in zip(roots, outputs, values):
        assert nodes[root] == [3, tag, 4 if tag == 9 else 1, 0, 0, [source]]
        bad.append(f"(distinct v{source} {value})")
    _, left_a, left_b, _, _, got_a, got_b, fee = (f"v{r[1]}" for r in outputs)
    bad.append(f"(and allowed (distinct (+ x0 x1) (+ {left_a} {left_b} {got_a} {got_b} {fee})))")
    terms.extend(["(assert (or " + " ".join(bad) + "))", "(check-sat)", ""])
    return "\n".join(terms)


def verify(channel, spec):
    code = channel(19, spec["policy"])[1]
    assert code == spec["code"]
    checks = [solve(query(channel, code), b"unsat")]
    for index, value in [(4, 0), (5, 3), (7, 3), (8, 19)]:
        other = deepcopy(spec["policy"])
        other[3][index] = [1, value]
        checks.append(solve(query(channel, channel(19, other)[1]), b"sat"))
    rows = []
    for (free, earned), amount, mode in product(
        [
            (0, 0),
            (0, 19),
            (1, 0),
            (1, 20),
            (2, 41),
            (19, 1),
            (20, 20),
            (22, 99),
            (100, 0),
            (MAX, 1),
            (1, MAX),
            (MAX, MAX),
        ],
        [0, 1, 2, 19, 20, 21, 39, 40, 41, 10**9],
        range(4),
    ):
        gross = amount * 4 if mode == 3 else amount
        fee = (gross * 5 + 99) // 100 if mode == 1 else 0
        f = 0 if mode == 2 else min(free, gross)
        e = gross - f
        net_f = max(0, f - fee)
        net_e = gross - fee - net_f
        result = [
            [5, earned >= e],
            *[[0, x] for x in [free - f, max(0, earned - e), f, e, net_f, net_e, fee]],
        ]
        args = [free, earned, amount, mode]
        assert channel(34, code, args, [])[3] == [1, result]
        rows.append([args, result])
    return [len(rows), digest(packed(rows)), *checks]
