from copy import deepcopy
from itertools import product
from holdings_proof import solve
from model import digest, packed

MAX = 2**64 - 1


def obligation(channel, code, index):
    _, (version, reads, body, outputs, pool, graph) = channel(12, code)
    assert version == 4 and not reads and not pool and graph[:2] == [1, 0]
    nodes, roots = graph[2:]
    assert len(nodes) == len(body) + len(outputs) and roots == list(range(len(body), len(nodes)))
    query = ["(set-logic QF_LIA)"]
    limits = [[9, MAX], [1, 1, 1, 1]][index]
    for i, cap in enumerate(limits):
        query.extend([f"(declare-const x{i} Int)", f"(assert (<= 0 x{i} {cap}))"])
    if index == 0:
        query.extend(
            [
                "(define-fun gross () Int (ite (or (= x0 5) (= x0 8)) x1 0))",
                "(define-fun fee () Int (div (+ (* 5 gross) 99) 100))",
            ]
        )
        wants = ["(not (or (= x0 0) (= x0 3) (= x0 4) (= x0 9)))", "(- gross fee)", "fee"]
        assert [o[0] for o in outputs] == [9, 0, 0]
    else:
        wants = ["(ite (= x0 1) 1 (ite (= x1 0) 2 (ite (= x2 0) 3 (ite (= x3 0) 4 0))))"]
        assert [o[0] for o in outputs] == [0]
    failures = []
    for i, (op, a, b) in enumerate(body):
        tag, kind, ty, effect, value, deps = nodes[i]
        assert tag == 2 and kind == op and not effect
        if op in (1, 10):
            assert value == a and not deps and (op != 10 or a < len(limits))
            expr = str(a) if op == 1 else f"x{a}"
        else:
            assert deps == [a, b] and max(deps) < i and value == 0
            if op == 45:
                expr = f"(ite v{a} v{b} 0)"
            else:
                symbol = {32: "+", 33: "-", 35: ">=", 38: "div", 39: "mod", 40: "=", 41: "and", 42: "or"}[
                    op
                ]
                if op in (38, 39):
                    assert body[b][0] == 1
                    failures.append(f"(<= v{b} 0)")
                expr = f"({symbol} v{a} v{b})"
        sort = {1: "Int", 4: "Bool"}[ty]
        query.append(f"(define-fun v{i} () {sort} {expr})")
        if ty == 1:
            failures.append(f"(not (<= 0 v{i} {MAX}))")
    for root, (tag, src, _), wanted in zip(roots, outputs, wants):
        assert nodes[root] == [3, tag, 4 if tag == 9 else 1, 0, 0, [src]]
        failures.append(f"(distinct v{src} {wanted})")
    query.extend(["(assert (or " + " ".join(failures) + "))", "(check-sat)", ""])
    return "\n".join(query)


def verify(channel, spec):
    answers = []
    for index, policy in enumerate(spec["policy"]):
        code = channel(19, policy)[1]
        assert code == spec["code"][index]
        bad = deepcopy(policy)
        pos, old, new = [(6, 20, 19), (8, 4, 3)][index]
        assert bad[3][pos] == [1, old]
        bad[3][pos][1] = new
        mutant = channel(19, bad)[1]
        assert mutant != code
        answers.append(
            [
                solve(obligation(channel, code, index), b"unsat"),
                solve(obligation(channel, mutant, index), b"sat"),
            ]
        )
    rows = []
    amounts = [
        0,
        1,
        2,
        9,
        18,
        19,
        20,
        21,
        39,
        40,
        41,
        99,
        100,
        101,
        2**32 - 1,
        10**9,
        MAX // 5,
        MAX - 1,
        MAX,
    ]
    for phase, amount in product(range(10), amounts):
        paid = amount if phase in (5, 8) else 0
        fee = (paid * 5 + 99) // 100
        want = [[5, phase not in (0, 3, 4, 9)], [0, paid - fee], [0, fee]]
        assert channel(34, spec["code"][0], [phase, amount], [])[3] == [1, want]
        rows.append([phase, amount, want])
    for a, b, c, d in product(range(2), repeat=4):
        expect = 1 if a else 2 if not b else 3 if not c else 4 if not d else 0
        values = [a, b, c, d]
        assert channel(34, spec["code"][1], values, [])[3] == [1, [[0, expect]]]
        rows.append([values, expect])
    return [*answers, len(rows), digest(packed(rows))]
